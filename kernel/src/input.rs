// Aster Kernel — virtio-input 键盘驱动
//
// QEMU 的 virtio-keyboard-device 挂在 virtio-mmio 上（DeviceID = 18）。
// 它只有一条队列：queue 0 = eventq，方向是"设备→驱动"。
// 每个事件 8 字节，全部小端：u16 type | u16 code | u32 value
//   type 0 = EV_SYN（一次上报结束）、1 = EV_KEY（按键，code 为 Linux 键码）、
//   2 = EV_REL（相对位移，鼠标用）。
// 我们挂 8 个 8 字节缓冲循环使用，每消费一个就立刻归还，否则键盘会卡住。
#![allow(static_mut_refs)]

use crate::virtio::{self, Device, Queue};

const QSIZE: u16 = 8;
const EV_KEY: u16 = 1;

const KEY_ESC: u16 = 1;
const KEY_BKSP: u16 = 14;
const KEY_TAB: u16 = 15;
const KEY_ENTER: u16 = 28;
const KEY_LCTRL: u16 = 29;
const KEY_LSHIFT: u16 = 42;
const KEY_RSHIFT: u16 = 54;
const KEY_SPACE: u16 = 57;
const KEY_CAPS: u16 = 58;
const KEY_RCTRL: u16 = 97;
const KEY_HOME: u16 = 102;
const KEY_UP: u16 = 103;
const KEY_PGUP: u16 = 104;
const KEY_LEFT: u16 = 105;
const KEY_RIGHT: u16 = 106;
const KEY_END: u16 = 107;
const KEY_DOWN: u16 = 108;
const KEY_PGDN: u16 = 109;
const KEY_DEL: u16 = 111;
const REL_WHEEL: u16 = 8;
const REL_HWHEEL: u16 = 6;

#[repr(C, align(4096))]
struct QMem {
    raw: [u8; 8192],
}

static mut QMEM: QMem = QMem { raw: [0; 8192] };
static mut EVBUF: [[u8; 8]; QSIZE as usize] = [[0; 8]; QSIZE as usize];

static mut KB_DEV: Option<Device> = None;
static mut KB_Q: Queue = Queue::empty();
static mut KB_OK: bool = false;

// 键盘字符环形缓冲：shell 和桌面都从这里取
const RING: usize = 128;
static mut RING_BUF: [u8; RING] = [0; RING];
static mut RING_HEAD: usize = 0;
static mut RING_TAIL: usize = 0;

static mut SHIFT: bool = false;
static mut CAPS: bool = false;
static mut CTRL: bool = false;
static mut MS_EVENTS: u32 = 0;
static mut WHEEL: i32 = 0;
static mut EVENTS: u32 = 0; // 累计收到的事件数，便于诊断

static mut MSMEM: QMem = QMem { raw: [0; 8192] };
static mut MEVBUF: [[u8; 8]; QSIZE as usize] = [[0; 8]; QSIZE as usize];
static mut MS_DEV: Option<Device> = None;
static mut MS_Q: Queue = Queue::empty();
static mut MS_OK: bool = false;

const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;

static mut MX: i32 = 760;
/// 相对鼠标的增益：真实鼠标/USB 透传给的位移常常"太肉"，1.0 走 1 像素在 1024 宽的屏上像拖泥带水
const REL_GAIN_NUM: i32 = 10;
const REL_GAIN_DEN: i32 = 10;
static mut REMX: i32 = 0;
static mut REMY: i32 = 0;
static mut MY: i32 = 600;
static mut MBTN: u8 = 0;

const CQ: usize = 8;
static mut CLICK_Q: [(i32, i32, bool); CQ] = [(0, 0, false); CQ];
static mut CQ_HEAD: usize = 0;
static mut CQ_TAIL: usize = 0;

/// 读 virtio-input 的设备名（前 16 字节），用来区分键盘和鼠标
fn device_name(dev: &Device) -> [u8; 16] {
    dev.write_config_u8(0, 1); // VIRTIO_INPUT_CFG_ID_NAME
    dev.write_config_u8(1, 0);
    let size = dev.read_config_u8(2) as usize;
    let mut buf = [0u8; 16];
    for i in 0..size.min(16) {
        buf[i] = dev.read_config_u8(8 + i as u64);
    }
    buf
}

/// 读 virtio-input 的能力位图（VIRTIO_INPUT_CFG_EV_BITS）
/// select=1(EV_BITS)、subsel=事件类型，返回该类型支持的事件码位图。
fn ev_bits(dev: &Device, ev: u8) -> u32 {
    const CFG_EV_BITS: u8 = 5; // VIRTIO_INPUT_CFG_EV_BITS（1 是 ID_NAME，以前写错读到 0）
    dev.write_config_u8(0, CFG_EV_BITS);
    dev.write_config_u8(1, ev);
    let size = dev.read_config_u8(2) as usize;
    let mut m = 0u32;
    for i in 0..size.min(4) {
        let b = dev.read_config_u8(8 + i as u64);
        m |= (b as u32) << (8 * i);
    }
    m
}

/// 判断是不是指针设备：有 EV_ABS（平板/绝对坐标）或 EV_REL（真实鼠标）就是。
/// 光看名字会错 —— QEMU 的 "QEMU Virtio Tablet" 名字被截成 16 字节且不含 "Mouse"，
/// 以前就被当成键盘了，正好导致 VNC 里鼠标不动、键盘也收不到。
fn is_mouse(dev: &Device) -> bool {
    if ev_bits(dev, EV_ABS as u8) != 0 || ev_bits(dev, EV_REL as u8) != 0 {
        return true;
    }
    let n = device_name(dev);
    n.windows(4).any(|w| {
        w.eq_ignore_ascii_case(b"Mous") || w.eq_ignore_ascii_case(b"Tabl")
    })
}

/// 先把设备拉到 DRIVER_OK 之前的状态（两条队列共用这段）
fn bring_up(dev: &Device) -> bool {
    dev.reset();
    let mut st = virtio::STATUS_ACK;
    dev.set_status(st);
    st |= virtio::STATUS_DRIVER;
    dev.set_status(st);
    // 现代 MMIO 设备必须收下 VIRTIO_F_VERSION_1（bit 32），否则队列不会被设备当真
    dev.set_features(1u64 << 32);
    if dev.version == 2 {
        st |= virtio::STATUS_FEATURES_OK;
        dev.set_status(st);
        if dev.status() & virtio::STATUS_FEATURES_OK == 0 {
            return false;
        }
    }
    true
}

/// 初始化键盘。找不到设备就返回 false，串口输入照常可用。
pub fn init() -> bool {
    let mut kb: Option<Device> = None;
    let mut ms: Option<Device> = None;
    for i in 0..4 {
        match virtio::find(virtio::DEV_INPUT, i) {
            Some(d) => {
                let n = device_name(&d);
                let len = n.iter().position(|&b| b == 0).unwrap_or(n.len());
                let shown = core::str::from_utf8(&n[..len]).unwrap_or("?");
                let mouse = is_mouse(&d);
                crate::println!(
                    "[IN] virtio-input slot {} name={:?} mouse={} abs={:#x} rel={:#x} key={:#x}",
                    d.slot,
                    shown,
                    mouse,
                    ev_bits(&d, EV_ABS as u8),
                    ev_bits(&d, EV_REL as u8),
                    ev_bits(&d, 1)
                );
                if mouse {
                    if ms.is_none() {
                        ms = Some(d);
                    }
                } else if kb.is_none() {
                    kb = Some(d);
                } else if ms.is_none() {
                    // 两个都读不出名字：按出现顺序，第二个当鼠标
                    ms = Some(d);
                }
            }
            None => break,
        }
    }
    let mut any = false;
    if let Some(d) = kb {
        any |= kb_init(d);
    }
    if let Some(d) = ms {
        any |= ms_init(d);
    }
    any
}

fn kb_init(dev: Device) -> bool {
    if !bring_up(&dev) {
        return false;
    }
    unsafe {
        let base = core::ptr::addr_of_mut!(QMEM) as *mut u8;
        let desc = base as *mut virtio::Desc;
        let avail = base.add((QSIZE as usize) * 16) as *mut virtio::Avail;
        let used = base.add(4096) as *mut virtio::Used;

        KB_Q.bind(desc, avail, used, QSIZE);

        let ok = if dev.version == 2 {
            dev.setup_queue(0, desc, avail, used, QSIZE)
        } else {
            dev.setup_queue_legacy(0, base as u64, QSIZE)
        };
        if !ok {
            return false;
        }

        for i in 0..QSIZE {
            let idx = match KB_Q.alloc() {
                Some(v) => v,
                None => break,
            };
            let a = core::ptr::addr_of!(EVBUF[i as usize]) as u64;
            KB_Q.set(idx, a, 8, virtio::DESC_F_WRITE, 0);
            KB_Q.submit(idx);
        }

        dev.add_status(virtio::STATUS_DRIVER_OK);
        dev.notify(0);

        KB_DEV = Some(dev);
        KB_OK = true;
    }
    true
}

fn ms_init(dev: Device) -> bool {
    if !bring_up(&dev) {
        return false;
    }
    unsafe {
        let base = core::ptr::addr_of_mut!(MSMEM) as *mut u8;
        let desc = base as *mut virtio::Desc;
        let avail = base.add((QSIZE as usize) * 16) as *mut virtio::Avail;
        let used = base.add(4096) as *mut virtio::Used;

        MS_Q.bind(desc, avail, used, QSIZE);

        let ok = if dev.version == 2 {
            dev.setup_queue(0, desc, avail, used, QSIZE)
        } else {
            dev.setup_queue_legacy(0, base as u64, QSIZE)
        };
        if !ok {
            return false;
        }

        for i in 0..QSIZE {
            let idx = match MS_Q.alloc() {
                Some(v) => v,
                None => break,
            };
            let a = core::ptr::addr_of!(MEVBUF[i as usize]) as u64;
            MS_Q.set(idx, a, 8, virtio::DESC_F_WRITE, 0);
            MS_Q.submit(idx);
        }

        dev.add_status(virtio::STATUS_DRIVER_OK);
        dev.notify(0);

        MS_DEV = Some(dev);
        MS_OK = true;
    }
    true
}

pub fn available() -> bool {
    unsafe { KB_OK }
}

/// 诊断口径：(键盘事件数, 鼠标事件数, 键盘可用, 鼠标可用, 待取滚轮)
pub fn stats() -> (u32, u32, bool, bool, i32) {
    unsafe { (EVENTS, MS_EVENTS, KB_OK, MS_OK, WHEEL) }
}

pub fn shift_on() -> bool { unsafe { SHIFT } }
pub fn caps_on() -> bool { unsafe { CAPS } }
pub fn ctrl_on() -> bool { unsafe { CTRL } }

/// 取走累计滚轮（正 = 向上滚）
pub fn take_wheel() -> i32 {
    unsafe {
        let w = WHEEL;
        WHEEL = 0;
        w
    }
}

/// 收事件（非阻塞）。shell 的空闲循环、桌面刷新循环都会调它。
pub fn poll() {
    poll_kb();
    poll_ms();
}

fn poll_kb() {
    if unsafe { !KB_OK } {
        return;
    }
    loop {
        let head = unsafe { KB_Q.pop_used() };
        let (id, _len) = match head {
            Some(v) => v,
            None => break,
        };
        let id = id as u16;
        let buf = unsafe { core::ptr::addr_of!(EVBUF[id as usize]) as *const u8 };
        let typ = unsafe { u16::from_le_bytes([*buf, *buf.add(1)]) };
        let code = unsafe { u16::from_le_bytes([*buf.add(2), *buf.add(3)]) };
        let val = unsafe { u32::from_le_bytes([*buf.add(4), *buf.add(5), *buf.add(6), *buf.add(7)]) };
        unsafe {
            EVENTS = EVENTS.wrapping_add(1);
            if EVENTS == 1 {
                crate::println!("[IN] 键盘首个事件：typ={} code={} val={}（通路已打通）", typ, code, val);
            }
        }

        if typ == EV_KEY {
            key_event(code, val);
        }

        unsafe {
            let a = core::ptr::addr_of!(EVBUF[id as usize]) as u64;
            KB_Q.set(id, a, 8, virtio::DESC_F_WRITE, 0);
            KB_Q.submit(id);
        }
        if let Some(dev) = unsafe { KB_DEV } {
            dev.notify(0);
        }
    }
}

fn poll_ms() {
    if unsafe { !MS_OK } {
        return;
    }
    loop {
        let head = unsafe { MS_Q.pop_used() };
        let (id, _len) = match head {
            Some(v) => v,
            None => break,
        };
        let id = id as u16;
        let buf = unsafe { core::ptr::addr_of!(MEVBUF[id as usize]) as *const u8 };
        let typ = unsafe { u16::from_le_bytes([*buf, *buf.add(1)]) };
        let code = unsafe { u16::from_le_bytes([*buf.add(2), *buf.add(3)]) };
        let val = unsafe { u32::from_le_bytes([*buf.add(4), *buf.add(5), *buf.add(6), *buf.add(7)]) };

        unsafe { MS_EVENTS = MS_EVENTS.wrapping_add(1) };
        mouse_event(typ, code, val);

        unsafe {
            let a = core::ptr::addr_of!(MEVBUF[id as usize]) as u64;
            MS_Q.set(id, a, 8, virtio::DESC_F_WRITE, 0);
            MS_Q.submit(id);
        }
        if let Some(dev) = unsafe { MS_DEV } {
            dev.notify(0);
        }
    }
}

fn mouse_event(typ: u16, code: u16, val: u32) {
    match typ {
        EV_REL => {
            // val 是相对位移，可能为负（u32 回绕）
            let d = val as i32;
            match code {
                0 => unsafe {
                    let acc = d * REL_GAIN_NUM + REMX;
                    MX = (MX + acc / REL_GAIN_DEN).clamp(0, crate::fb::width() as i32 - 1);
                    REMX = acc % REL_GAIN_DEN;
                },
                1 => unsafe {
                    let acc = d * REL_GAIN_NUM + REMY;
                    MY = (MY + acc / REL_GAIN_DEN).clamp(0, crate::fb::height() as i32 - 1);
                    REMY = acc % REL_GAIN_DEN;
                },
                REL_WHEEL => unsafe { WHEEL = (WHEEL - d).clamp(-50, 50) },
                REL_HWHEEL => {}
                _ => {}
            }
        }
        EV_ABS => {
            // 绝对坐标设备（QEMU virtio-tablet / VNC 指针）：0..32767 映射到"当下这块屏幕"
            // 以前把 1024x768 写死，换成别的分辨率（比如 1280x800 的云桌面）就整片偏掉
            let w = crate::fb::width() as i64;
            let h = crate::fb::height() as i64;
            let v = (val as i64).clamp(0, 32767);
            match code {
                ABS_X => unsafe { MX = ((v * (w - 1)) / 32767).clamp(0, w - 1) as i32 },
                ABS_Y => unsafe { MY = ((v * (h - 1)) / 32767).clamp(0, h - 1) as i32 },
                _ => {}
            }
        }
        EV_KEY if code == BTN_LEFT => {
            let pressed = val != 0;
            unsafe {
                if pressed {
                    MBTN |= 1;
                } else {
                    MBTN &= !1;
                }
                let tail = CQ_TAIL;
                CLICK_Q[tail] = (MX, MY, pressed);
                CQ_TAIL = (tail + 1) % CQ;
            }
        }
        _ => {}
    }
}

fn key_event(code: u16, val: u32) {
    // val: 1 = 按下，0 = 抬起，2 = 自动重复
    if code == KEY_LSHIFT || code == KEY_RSHIFT {
        unsafe { SHIFT = val != 0 };
        return;
    }
    if code == KEY_LCTRL || code == KEY_RCTRL {
        unsafe { CTRL = val != 0 };
        return;
    }
    if code == KEY_CAPS {
        if val == 1 {
            unsafe { CAPS = !CAPS };
        }
        return;
    }
    if val == 0 {
        return;
    }
    // 控制键先翻译成 shell 认识的单字节
    match code {
        KEY_ENTER => return push(b'\n'),
        KEY_BKSP => return push(0x08),
        KEY_TAB => return push(b'\t'),
        KEY_ESC => return push(0x1B),
        KEY_SPACE => return push(b' '),
        KEY_DEL => return push(0x7F),
        // 方向键复用 shell 的历史伪键（0x90 上一条 / 0x91 下一条）
        KEY_UP => return push(0x90),
        KEY_DOWN => return push(0x91),
        KEY_LEFT => return push(0x92),
        KEY_RIGHT => return push(0x93),
        KEY_HOME => return push(0x94),
        KEY_END => return push(0x95),
        KEY_PGUP => return push(0x96),
        KEY_PGDN => return push(0x97),
        _ => {}
    }
    // Ctrl+字母 → 控制字节（Ctrl+A=0x01 … Ctrl+Z=0x1A），编辑器/终端都认
    if unsafe { CTRL } {
        if let Some((c, _)) = key_to_char(code) {
            let lc = c.to_ascii_lowercase();
            if lc.is_ascii_alphabetic() {
                return push(lc - b'a' + 1);
            }
        }
    }
    if let Some((plain, shifted)) = key_to_char(code) {
        let upper = unsafe { SHIFT ^ CAPS };
        // 字母受 Shift/CapsLock 影响，符号只受 Shift 影响
        let c = if updated_shift() {
            shifted
        } else if upper && plain.is_ascii_alphabetic() {
            plain.to_ascii_uppercase()
        } else {
            plain
        };
        push(c);
    }
}

fn updated_shift() -> bool {
    unsafe { SHIFT }
}

/// Linux 键码 → (无 Shift, 有 Shift) 两套字符
fn key_to_char(code: u16) -> Option<(u8, u8)> {
    let p = match code {
        2 => (b'1', b'!'),
        3 => (b'2', b'@'),
        4 => (b'3', b'#'),
        5 => (b'4', b'$'),
        6 => (b'5', b'%'),
        7 => (b'6', b'^'),
        8 => (b'7', b'&'),
        9 => (b'8', b'*'),
        10 => (b'9', b'('),
        11 => (b'0', b')'),
        12 => (b'-', b'_'),
        13 => (b'=', b'+'),
        16 => (b'q', b'Q'),
        17 => (b'w', b'W'),
        18 => (b'e', b'E'),
        19 => (b'r', b'R'),
        20 => (b't', b'T'),
        21 => (b'y', b'Y'),
        22 => (b'u', b'U'),
        23 => (b'i', b'I'),
        24 => (b'o', b'O'),
        25 => (b'p', b'P'),
        26 => (b'[', b'{'),
        27 => (b']', b'}'),
        30 => (b'a', b'A'),
        31 => (b's', b'S'),
        32 => (b'd', b'D'),
        33 => (b'f', b'F'),
        34 => (b'g', b'G'),
        35 => (b'h', b'H'),
        36 => (b'j', b'J'),
        37 => (b'k', b'K'),
        38 => (b'l', b'L'),
        39 => (b';', b':'),
        40 => (b'\'', b'"'),
        41 => (b'`', b'~'),
        43 => (b'\\', b'|'),
        44 => (b'z', b'Z'),
        45 => (b'x', b'X'),
        46 => (b'c', b'C'),
        47 => (b'v', b'V'),
        48 => (b'b', b'B'),
        49 => (b'n', b'N'),
        50 => (b'm', b'M'),
        51 => (b',', b'<'),
        52 => (b'.', b'>'),
        53 => (b'/', b'?'),
        _ => return None,
    };
    Some(p)
}

fn push(c: u8) {
    unsafe {
        let tail = RING_TAIL;
        let next = (tail + 1) % RING;
        if next != RING_HEAD {
            RING_BUF[tail] = c;
            RING_TAIL = next;
        }
    }
}

/// 从别处喂一个字符（软键盘用）：和真键盘走同一条环，shell 不用改
pub fn push_char(c: u8) {
    push(c);
}

/// 取一个字符（非阻塞）
pub fn read_char() -> Option<u8> {
    unsafe {
        if RING_HEAD == RING_TAIL {
            return None;
        }
        let c = RING_BUF[RING_HEAD];
        RING_HEAD = (RING_HEAD + 1) % RING;
        Some(c)
    }
}

/// 有没有待处理的字符
pub fn pending() -> bool {
    unsafe { RING_HEAD != RING_TAIL }
}

pub fn event_count() -> u32 {
    unsafe { EVENTS }
}

// ---------------- 鼠标对外状态 ----------------

pub fn mouse_available() -> bool {
    unsafe { MS_OK }
}

pub fn mouse_pos() -> (i32, i32) {
    unsafe { (MX, MY) }
}

pub fn mouse_buttons() -> u8 {
    unsafe { MBTN }
}

/// 取一个点击事件（x, y, 是否按下），队列空返回 None
pub fn take_click() -> Option<(i32, i32, bool)> {
    unsafe {
        if CQ_HEAD == CQ_TAIL {
            return None;
        }
        let e = CLICK_Q[CQ_HEAD];
        CQ_HEAD = (CQ_HEAD + 1) % CQ;
        Some(e)
    }
}

// —— 调试注入 ——
// 事件与真实设备走同一个 `mouse_event()` 状态机，因此能真实驱动置顶/拖拽/开窗逻辑。
// 用途：无显示环境下对 UI 交互做自动化回归（`sim` 命令）。

pub fn inject_move_to(x: i32, y: i32) {
    unsafe {
        MX = x.clamp(0, crate::fb::width() as i32 - 1);
        MY = y.clamp(0, crate::fb::height() as i32 - 1);
    }
    crate::cursor::invalidate();
}

pub fn inject_btn(down: bool) {
    mouse_event(EV_KEY, BTN_LEFT, if down { 1 } else { 0 });
}

// —— 真实 HID 设备（树莓派 DWC2）用这几条注入 ——
// 比 `sim` 那套更进一步：键码走 Linux input event 同一套编码，位移走相对量。

static mut USB_BTN: u8 = 0;

pub fn inject_key(linux_code: u16, down: bool) {
    key_event(linux_code, if down { 1 } else { 0 });
}

pub fn inject_move_rel(dx: i32, dy: i32) {
    if dx != 0 {
        mouse_event(EV_REL, 0, dx as u32);
    }
    if dy != 0 {
        mouse_event(EV_REL, 1, dy as u32);
    }
    crate::cursor::invalidate();
}

/// idx: 0=左 1=右 2=中。UI 目前只响应左键，其余仍记录状态。
pub fn inject_btn_any(idx: u8, down: bool) {
    match idx {
        0 => mouse_event(EV_KEY, BTN_LEFT, if down { 1 } else { 0 }),
        1 => mouse_event(EV_KEY, BTN_RIGHT, if down { 1 } else { 0 }),
        2 => mouse_event(EV_KEY, BTN_MIDDLE, if down { 1 } else { 0 }),
        _ => {}
    }
}

pub fn usb_btn_state() -> u8 {
    unsafe { USB_BTN }
}

pub fn usb_set_btn(v: u8) {
    unsafe { USB_BTN = v };
}

// Aster Kernel — 应用框架（P5-5）：用户态 app 的窗口与事件
//
// 一个 app 一个 ELF，自己开窗、自己画。内核只做四件事：
//   1070 win_create(title,w,h)  登记一个用户窗口（最多 1 个，720×480）
//   1071 win_map              给这个 app 铺 64 页帧缓冲，返回用户态可写地址
//   1072 win_present          把帧缓冲（按物理页）搬进桌面合成层
//   1073 win_poll(ev*)        取一条事件：1 键盘 / 2 点击 / 3 关闭
//   1074 win_close            关窗
// 事件队列是内核里的小环，app 轮询；app 退出后内核把窗口一并收掉。
#![allow(static_mut_refs)]

use crate::mmu;

pub const W: u32 = 720;
pub const H: u32 = 480;
/// 当前这扇窗的实际尺寸（app 可以开小于 320×200 的窗）
static mut CW: u32 = W;
static mut CH: u32 = H;
pub const TITLE_H: i32 = 26;
pub const BORDER: i32 = 4;
pub const FRAME_BYTES: u64 = (W as u64) * (H as u64) * 4;
pub const FRAME_PAGES: usize = (FRAME_BYTES as usize + 4095) / 4096;

/// 桌面上的位置：按实际窗口大小居中（大窗不再固定右下角）
static mut X: i32 = 636;
static mut Y: i32 = 366;

#[inline]
fn wx() -> i32 { unsafe { X } }
#[inline]
fn wy() -> i32 { unsafe { Y } }

static mut OPEN: bool = false;
static mut OWNER: u32 = 0;
static mut TITLE: [u8; 32] = [0; 32];
static mut TLEN: usize = 0;
static mut FOCUSED: bool = false;
// 事件环：[kind, a, b] × 8
static mut EVQ: [[i32; 3]; 8] = [[0; 3]; 8];
static mut EVH: usize = 0;
static mut EVT: usize = 0;
static mut CLOSING: bool = false;
/// 帧缓冲 64 页的物理地址缓存（内核在 EL1 下不能直接读用户 VA，
/// 这里按 pa 访问：内核 identity 映射覆盖物理 RAM）
static mut PAS: [u64; mmu::user_va::WIN_BUF_PAGES] = [0; mmu::user_va::WIN_BUF_PAGES];
// 文字层：app 自己不便带字模，1075 把字符串登记下来，compose 在内容之上用
// UI 字体画出来；1076 每帧开头清空，app 重建自己的文字即可。
const TXT_MAX: usize = 192;  // 富文本界面：一屏几十个 token 也不掉字
static mut TXT: [(i32, i32, usize, u32, [u8; 80]); TXT_MAX] =
    [(0, 0, 0, 0, [0; 80]); TXT_MAX];
static mut TXTN: usize = 0;

pub fn is_open() -> bool {
    unsafe { OPEN }
}

pub fn text(x: i32, y: i32, s: &str, color: u32) {
    unsafe {
        if TXTN >= TXT_MAX || s.is_empty() {
            return;
        }
        let n = s.len().min(79);
        let mut buf = [0u8; 80];
        buf[..n].copy_from_slice(&s.as_bytes()[..n]);
        TXT[TXTN] = (x, y, n, color, buf);
        TXTN += 1;
    }
}

pub fn text_clear() {
    unsafe { TXTN = 0 }
}

pub fn focused() -> bool {
    unsafe { OPEN && FOCUSED }
}

pub fn set_focus(v: bool) {
    unsafe { FOCUSED = v }
}

pub fn owner() -> u32 {
    unsafe { OWNER }
}

fn push(kind: i32, a: i32, b: i32) {
    unsafe {
        if (EVT + 1) % EVQ.len() == EVH {
            return; // 环满：丢最旧的语义交给调用方轮询频率
        }
        EVQ[EVT] = [kind, a, b];
        EVT = (EVT + 1) % EVQ.len();
    }
}

fn pop(out: &mut [i32; 3]) -> bool {
    unsafe {
        if EVH == EVT {
            return false;
        }
        *out = EVQ[EVH];
        EVH = (EVH + 1) % EVQ.len();
        true
    }
}

/// 1070：登记一个用户窗口。只允许一个；尺寸上限 720×480（缓冲就那么大）
pub fn create(title: &str, w: u32, h: u32) -> i64 {
    unsafe {
        if w > W || h > H || w == 0 || h == 0 {
            return -22;
        }
        CW = w;
        CH = h;
        let (fw, fh) = crate::fb::desktop_size();
        let ww = w as i32 + BORDER * 2;
        let hh = h as i32 + TITLE_H + BORDER;
        X = ((fw as i32 - ww) / 2).max(8);
        Y = ((fh as i32 - hh) / 2 - 24).max(44);
        OPEN = true;
        OWNER = crate::sched::current_id();
        FOCUSED = true;
        CLOSING = false;
        EVH = 0;
        EVT = 0;
        let n = title.len().min(TITLE.len() - 1);
        TITLE[..n].copy_from_slice(&title.as_bytes()[..n]);
        TLEN = n;
        crate::println!("[APP] 开窗「{}」{}×{}，属任务 {}", title, w, h, OWNER);
        crate::fb::layer_invalidate(1);
        crate::ui::redraw();
        1
    }
}

/// 1071：铺帧缓冲页，返回用户地址（失败 -12）
pub fn map() -> i64 {
    let sp = match crate::sched::current_space() {
        Some(s) => s,
        None => return -22,
    };
    let mut pas = [0u64; mmu::user_va::WIN_BUF_PAGES];
    if !mmu::map_win_buf(sp, &mut pas) {
        return -12;
    }
    unsafe { PAS = pas };
    // exec 接 app 时物理页可能带着上一个应用的字：开窗先清零
    unsafe {
        let p = mmu::user_va::WIN_BUF as *mut u8;
        for i in 0..(FRAME_BYTES as usize) {
            core::ptr::write_volatile(p.add(i), 0);
        }
    }
    crate::println!("[APP] 帧缓冲 {:#x}，{} 字节", mmu::user_va::WIN_BUF, FRAME_BYTES);
    mmu::user_va::WIN_BUF as i64
}

/// 把用户帧缓冲搬进桌面绘制缓冲。
/// 用户页在内核页表里同样有映射（new_space 里两张表共用同一批 L3），
/// 所以这里直接按 VA 读，一次一行 memcpy，不做 va_to_pa。
fn blit() {
    if !unsafe { OPEN } {
        return;
    }
    let dx = (wx() + BORDER) as u32;
    let dy = (wy() + TITLE_H + BORDER) as u32;
    let pas = unsafe { PAS };
    let (cw, ch) = unsafe { (CW as usize, CH as usize) };
    for y in 0..ch {
        let roff = y * (cw * 4);
        for x in 0..cw {
            let o = roff + x * 4;
            let pi = o >> 12;
            let pn = o & 0xfff;
            let v = unsafe { core::ptr::read_volatile((pas[pi] as usize + pn) as *const u32) };
            crate::fb::write_px(dx + x as u32, dy + y as u32, v);
        }
    }
}

/// 文字层：app 的界面文字用内核 UI 字体，不占用户帧缓冲。
/// compose 与 app 自己 present 都要画（app present 不走 UI 重绘）。
fn draw_text_layer() {
    let bx = wx() + BORDER;
    let by = wy() + TITLE_H + BORDER;
    unsafe {
        for i in 0..TXTN {
            let (tx, ty, n, c, buf) = TXT[i];
            if n == 0 {
                continue;
            }
            let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
            let color = if c == 0 { 0xdadde2 } else { c };
            crate::fb::draw_text_ui((bx + tx) as u32, (by + ty) as u32, s, color);
        }
    }
}

/// app 前台运行时 shell 阻塞，没人抽设备事件 —— 这里自己收鼠标/键盘，
/// 收到就入 app 事件队列，需要时让 UI 重绘一帧（窗口框与内容一起上屏）
static mut SIMB: [u8; 24] = [0; 24];
static mut SIMN: usize = 0;

/// app 前台时串口字符被前台从 stdin 抢走，shell 的 `sim` 命令轮不到执行。
/// 这里在 pump 里捎带解析 "sim click wx() wy()"，把鼠标注入回真实状态机，
/// 保证无显示环境下 app 的鼠标链路也能自动化回归。
fn sim_from_tty() -> Option<(i32, i32)> {
    if crate::tty::fg() == 0 {
        return None;
    }
    // 前缀 "sim click " 走注入；其余字符当键盘输入直接给 app，
    // 这样串口也能"打字"进应用窗（编辑器/终端测试都靠它）。
    const PFX: &[u8] = b"sim click ";
    let mut buf = [0u8; 16];
    let n = crate::tty::read(&mut buf);
    let mut res = None;
    unsafe {
        for i in 0..n {
            let c = buf[i];
            if SIMN < PFX.len() {
                if c == PFX[SIMN] {
                    SIMB[SIMN] = c;
                    SIMN += 1;
                    continue;
                }
                // 前缀失配：把攒下的字母原样吐给 app，再送当前字符
                let k = SIMN;
                SIMN = 0;
                for j in 0..k {
                    let _ = key(SIMB[j]);
                }
                if c != 0 {
                    let _ = key(c);
                }
                continue;
            }
            // 前缀已完整：攒坐标，等换行解析
            if c == b'\n' || c == b'\r' {
                let line = &SIMB[..SIMN];
                let mut it = line[PFX.len()..].split(|b| *b == b' ');
                let x = it.next().and_then(parse_num);
                let y = it.next().and_then(parse_num);
                if let (Some(x), Some(y)) = (x, y) {
                    res = Some((x, y));
                }
                SIMN = 0;
            } else if SIMN < SIMB.len() {
                SIMB[SIMN] = c;
                SIMN += 1;
            }
        }
    }
    res
}

fn parse_num(b: &[u8]) -> Option<i32> {
    if b.is_empty() {
        return None;
    }
    let mut neg = false;
    let mut i = 0usize;
    if b[0] == b'-' {
        neg = true;
        i = 1;
    }
    let mut v = 0i32;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            return None;
        }
        v = v * 10 + (b[i] - b'0') as i32;
        i += 1;
    }
    Some(if neg { -v } else { v })
}

pub fn pump() {
    if !unsafe { OPEN } {
        return;
    }
    if let Some((x, y)) = sim_from_tty() {
        crate::input::inject_move_to(x, y);
        crate::input::inject_btn(true);
        crate::input::inject_btn(false);

    }
    crate::input::poll();
    let mut need = false;
    while let Some((x, y, _pressed)) = crate::input::take_click() {
        let hitok = click(x, y);
        if hitok {
            need = true;
        }
    }
    if focused() {
        while let Some(c) = crate::input::read_char() {
            if !key(c) {
                break;
            }
            need = true;
        }
    }
    if need {
        crate::ui::redraw();
    }
}

pub fn present() {
    if !unsafe { OPEN } {
        return;
    }
    blit();
    draw_text_layer();
    crate::fb::present();
}

/// 1073：取一条事件。返回 1=有事件（写进 out），0=没有，3=该关了
pub fn poll(out: &mut [i32; 3]) -> i64 {
    unsafe {
        if CLOSING {
            CLOSING = false;
            return 3;
        }
        if pop(out) {
            1
        } else {
            0
        }
    }
}

/// 1074 / 桌面点红点：关窗
pub fn close() {
    unsafe {
        if !OPEN {
            return;
        }
        crate::println!("[APP] 关窗「{}」", core::str::from_utf8(&TITLE[..TLEN]).unwrap_or("?"));
        OPEN = false;
        FOCUSED = false;
        CLOSING = false;
        crate::fb::layer_invalidate(1);
    }
}

/// 命中：返回 (关闭按钮 / 内容区坐标)
pub enum Hit {
    Close,
    Body(i32, i32),
    Title,
}

pub fn hit(x: i32, y: i32) -> Option<Hit> {
    if !unsafe { OPEN } {
        return None;
    }
    let (cw, ch) = unsafe { (CW as i32, CH as i32) };
    let ww = cw + BORDER * 2;
    let hh = ch + TITLE_H + BORDER;
    if x < wx() || x > wx() + ww || y < wy() || y > wy() + hh {
        return None;
    }
    // 关闭圆点：标题栏右侧
    let cxb = wx() + ww - 20;
    let cyb = wy() + TITLE_H / 2;
    if (x - cxb) * (x - cxb) + (y - cyb) * (y - cyb) <= 64 {
        return Some(Hit::Close);
    }
    if y < wy() + TITLE_H {
        return Some(Hit::Title);
    }
    let bx = x - (wx() + BORDER);
    let by = y - (wy() + TITLE_H + BORDER);
    if bx >= 0 && bx < cw && by >= 0 && by < ch {
        Some(Hit::Body(bx, by))
    } else {
        None
    }
}

/// 桌面点击：先看看是不是点在 app 窗口上
pub fn click(x: i32, y: i32) -> bool {
    
    match hit(x, y) {
        Some(Hit::Close) => {
            close();
            // 关掉也要告诉 app 一声，让它体面退出
            unsafe { CLOSING = true };
            push(3, 0, 0);
            true
        }
        Some(Hit::Title) => {
            set_focus(true);
            crate::kb::set_open(false);
            true
        }
        Some(Hit::Body(bx, by)) => {
            set_focus(true);
            push(2, bx, by);
            true
        }
        None => false,
    }
}

/// 键盘：app 焦点时字符进事件队列（返回"吃掉了吗"）
pub fn key(c: u8) -> bool {
    if !focused() {
        return false;
    }
    push(1, c as i32, 0);
    true
}

/// 合成：阴影 + 卡片 + 标题栏 + 关闭点 + 用户帧
pub fn compose() {
    if !unsafe { OPEN } {
        return;
    }
    let (cw, ch) = unsafe { (CW as i32, CH as i32) };
    let ww = cw + BORDER * 2;
    let hh = ch + TITLE_H + BORDER;
    crate::fb::drop_shadow(wx() - 6, wy() - 6, (ww + 12) as u32, (hh + 12) as u32, 12);
    crate::fb::rounded_rect(wx(), wy(), ww as u32, hh as u32, 12, 0x191c22);
    // 标题栏
    crate::fb::rounded_rect(wx(), wy(), ww as u32, TITLE_H as u32, 10, 0x20242c);
    let t = unsafe { core::str::from_utf8(&TITLE[..TLEN]).unwrap_or("app") };
    crate::fb::draw_text_ui((wx() + 12) as u32, (wy() + 6) as u32, t, 0xdadde2);
    // 关闭圆点
    crate::fb::circle(wx() + ww - 20, wy() + TITLE_H / 2, 6, 0xe2705f, 255);
    // 外框（把用户帧的边压住，避免溢出）
    crate::fb::frame_rect((wx() + BORDER - 1) as u32, (wy() + TITLE_H + BORDER - 1) as u32, (cw + 2) as u32, (ch + 2) as u32, 0x2e333a);
    blit(); // 外层 ui::redraw 随后会统一 fb::present()
    draw_text_layer();
}

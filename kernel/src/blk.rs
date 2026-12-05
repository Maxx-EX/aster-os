//! virtio-blk（DeviceID 2）
//!
//! 只用 modern 队列（QEMU 默认 force-legacy=1，必须显式关掉）。
//! 每次请求是一条三段描述符链：16 字节请求头 → 512 字节数据 → 1 字节状态。

use crate::virtio::{self, Avail, Desc, Queue, Used};

const QSIZE: u16 = 8;
pub const SEC: usize = 512;

const REQ_IN: u32 = 0;
const REQ_OUT: u32 = 1;

#[repr(C, align(16))]
struct ReqHdr {
    ty: u32,
    reserved: u32,
    sector: u64,
}

#[repr(C, align(4096))]
struct Ring([u8; 4096]);

static mut RING: Ring = Ring([0; 4096]);
static mut HDR: ReqHdr = ReqHdr { ty: 0, reserved: 0, sector: 0 };
static mut DATA: [u8; SEC] = [0; SEC];
static mut STATUS: u8 = 0xff;

static mut DEV: Option<virtio::Device> = None;
static mut Q: Queue = Queue::empty();
static mut HAVE: bool = false;
static mut SECTORS: u64 = 0;
static mut REQS: u32 = 0;
static mut FAILS: u32 = 0;
static mut SD: bool = false;

pub fn init() -> bool {
    if let Some(d) = virtio::find(virtio::DEV_BLOCK, 0) {
        if arm(d) { return true; }
    }
    if crate::sdhci::init_block() {
        let sec = crate::sdhci::block_sectors();
        unsafe { SD = true; SECTORS = sec; }
        crate::println!("[BLK] SDHCI 块设备已就绪  {} 扇区 / {} MiB", sec, sec * 512 / (1024*1024));
        return true;
    }
    false
}

/// 把设备推到"能收请求"的状态（reset → ACK → DRIVER → FEATURES → 队列 → DRIVER_OK）。
/// init 和超时复位共用这一条路径，避免两套时序走偏。
fn arm(dev: virtio::Device) -> bool {
    dev.reset();
    let mut st = virtio::STATUS_ACK;
    dev.set_status(st);
    st |= virtio::STATUS_DRIVER;
    dev.set_status(st);

    // 不要任何可选特性：不协商 FLUSH / RO / 多队列，请求路径最简单
    dev.set_features(0);

    if dev.version == 2 {
        st |= virtio::STATUS_FEATURES_OK;
        dev.set_status(st);
        if dev.status() & virtio::STATUS_FEATURES_OK == 0 {
            crate::println!("[BLK] 设备拒绝特性协商");
            return false;
        }
    }

    let sectors = dev.read_config_u64(0);
    let ok = unsafe {
        let mem = core::ptr::addr_of_mut!(RING.0) as *mut u8;
        let desc = mem as *mut Desc;
        let avail = mem.add((QSIZE as usize) * core::mem::size_of::<Desc>()) as *mut Avail;
        let used = mem.add(2048) as *mut Used;
        crate::virtio::barrier();
        Q.bind(desc, avail, used, QSIZE);
        SECTORS = sectors;
        if dev.version == 2 {
            dev.setup_queue(0, desc, avail, used, QSIZE)
        } else {
            dev.setup_queue_legacy(0, mem as u64, QSIZE)
        }
    };
    if !ok {
        crate::println!("[BLK] 队列建立失败");
        return false;
    }

    dev.add_status(virtio::STATUS_DRIVER_OK);
    unsafe {
        DEV = Some(dev);
        HAVE = true;
        FAILS = 0;
    }
    true
}

pub fn available() -> bool {
    unsafe { HAVE || SD }
}

pub fn is_sd() -> bool {
    unsafe { SD }
}

/// 扇区数（512 字节为单位）
pub fn sectors() -> u64 {
    unsafe { if SD { crate::sdhci::block_sectors() } else { SECTORS } }
}

pub fn requests() -> u32 {
    unsafe { REQS }
}

unsafe fn request(write: bool, lba: u64) -> bool {
    let dev = match DEV {
        Some(d) => d,
        None => return false,
    };
    HDR.ty = if write { REQ_OUT } else { REQ_IN };
    HDR.reserved = 0;
    HDR.sector = lba;
    STATUS = 0xff;

    let hdr = core::ptr::addr_of!(HDR) as u64;
    let data = core::ptr::addr_of_mut!(DATA) as u64;
    let status = core::ptr::addr_of_mut!(STATUS) as u64;

    Q.set(0, hdr, 16, virtio::DESC_F_NEXT, 1);
    let dflags = virtio::DESC_F_NEXT | if write { 0 } else { virtio::DESC_F_WRITE };
    Q.set(1, data, SEC as u32, dflags, 2);
    Q.set(2, status, 1, virtio::DESC_F_WRITE, 0);

    Q.submit(0);
    dev.notify(0);

    // 超时按"真时间"算，不按自旋次数：慢机器（TCG / 云环境高负载）上
    // 5M 次 spin 可能根本不够一次 DMA 往返，旧计数法会误判并把队列彻底卡死。
    let t0 = crate::timer::now_ms();
    let mut timed_out = false;
    loop {
        if Q.pop_used().is_some() {
            break;
        }
        if crate::timer::now_ms().saturating_sub(t0) > 1200 {
            timed_out = true;
            break;
        }
        core::hint::spin_loop();
    }
    if timed_out {
        FAILS += 1;
        // 只在前几次和每 64 次打一行，别把串口刷满
        if FAILS <= 3 || FAILS % 64 == 0 {
            crate::println!("[BLK] 请求超时 lba={}（连续 {} 次，复位设备）", lba, FAILS);
        }
        // 超时后旧的描述符链可能还会回来，必须把设备整体复位，
        // 否则 used ring 与 avail idx 对不上，之后每个请求都超时。
        if !recover() {
            unsafe { HAVE = false };
            crate::println!("[BLK] 复位失败，块层停用（文件系统转为只读内存态）");
        }
        return false;
    }
    REQS += 1;
    unsafe { FAILS = 0 };
    STATUS == 0
}

/// 超时复位：拿现有设备句柄重走 arm，不重新 probe
fn recover() -> bool {
    let dev = match unsafe { DEV } {
        Some(d) => d,
        None => return false,
    };
    arm(dev)
}

pub fn read(lba: u64, buf: &mut [u8]) -> bool {
    if buf.len() > SEC {
        return false;
    }
    if unsafe { SD } {
        let ok = crate::sdhci::block_read(lba, buf);
        if ok { unsafe { REQS += 1; } }
        return ok;
    }
    if !unsafe { request(false, lba) } {
        return false;
    }
    unsafe {
        for i in 0..buf.len() {
            buf[i] = DATA[i];
        }
    }
    true
}

pub fn write(lba: u64, buf: &[u8]) -> bool {
    if buf.len() > SEC {
        return false;
    }
    if unsafe { SD } {
        let ok = crate::sdhci::block_write(lba, buf);
        if ok { unsafe { REQS += 1; } }
        return ok;
    }
    unsafe {
        for i in 0..SEC {
            DATA[i] = if i < buf.len() { buf[i] } else { 0 };
        }
        request(true, lba)
    }
}

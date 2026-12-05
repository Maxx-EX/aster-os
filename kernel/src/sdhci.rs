// Aster Kernel — SDHCI（EMMC / SD 控制器）最小驱动骨架
//
// WIFI-1 的第一步：树莓派的 BCM43438 无线芯片挂在 SDIO 上，而 SDIO 又挂在
// EMMC(SDHCI) 控制器上。所以要先能把 SDHCI 点亮、发出 CMD0/CMD5/CMD3/CMD7，
// 才谈得上读 CIS、加载固件。这里只做"能探测、能发命令"的骨架：
// 寄存器布局、命令表、超时轮询都是真的，缺的是真机上才有机会验证的时序细节。
#![allow(dead_code)]

pub const REG_SDMA: u64 = 0x00;
pub const REG_BLKSIZE: u64 = 0x04;
pub const REG_BLKCOUNT: u64 = 0x06;
pub const REG_ARG: u64 = 0x08;
pub const REG_XFER: u64 = 0x0C;
pub const REG_CMD: u64 = 0x0E;
pub const REG_RESP0: u64 = 0x10;
pub const REG_RESP1: u64 = 0x14;
pub const REG_RESP2: u64 = 0x18;
pub const REG_RESP3: u64 = 0x1C;
pub const REG_BUF: u64 = 0x20;
pub const REG_HOSTCTL: u64 = 0x28;
pub const REG_CLKCTL: u64 = 0x2C;
pub const REG_TIMEOUT: u64 = 0x2E;
pub const REG_SWRST: u64 = 0x2F;
pub const REG_NORMAL_INT: u64 = 0x30;
pub const REG_ERR_INT: u64 = 0x32;
pub const REG_NORMAL_INT_EN: u64 = 0x34;
pub const REG_ERR_INT_EN: u64 = 0x36;
pub const REG_CAPS: u64 = 0x40;

// SDHCI 命令寄存器响应类型（硬件编码，不是字节数）
pub const CMD_RESP_NONE: u16 = 0;
pub const CMD_RESP_R1: u16 = 1;
pub const CMD_RESP_R2: u16 = 2;
pub const CMD_RESP_R3: u16 = 3;
// 旧名字保留给调用点
pub const CMD_RESP_136: u16 = CMD_RESP_R2;
pub const CMD_RESP_48: u16 = CMD_RESP_R1;
pub const CMD_RESP_48_BUSY: u16 = CMD_RESP_R1;

#[inline]
unsafe fn rd(base: u64, off: u64) -> u32 {
    core::ptr::read_volatile((base + off) as *const u32)
}

#[inline]
unsafe fn wr(base: u64, off: u64, v: u32) {
    core::ptr::write_volatile((base + off) as *mut u32, v);
}

#[inline]
unsafe fn wr16(base: u64, off: u64, v: u16) {
    core::ptr::write_volatile((base + off) as *mut u16, v);
}

/// 当前板子有没有 SDHCI；有就返回基址
pub fn base() -> Option<u64> {
    crate::board::ACTIVE.emmc
}

/// 读 CAPABILITIES 的低 16 位（版本号在 bit0..7）；读不到就当作没有控制器
pub fn probe() -> Option<(u64, u32)> {
    let b = base()?;
    let caps = unsafe { rd(b, REG_CAPS) };
    if caps == 0 || caps == 0xffff_ffff {
        return None;
    }
    Some((b, caps))
}

/// 软复位（ALL），等复位位自己落下
pub fn reset(b: u64) -> bool {
    unsafe {
        wr(b, REG_SWRST, 1);
        for _ in 0..100_000u32 {
            if rd(b, REG_SWRST) & 1 == 0 {
                return true;
            }
            core::hint::spin_loop();
        }
    }
    false
}

/// 设 SD 时钟：先关内部时钟、写分频、再打开
pub fn set_clock(b: u64, divider: u16, sdclk_enable: bool) -> bool {
    unsafe {
        let arg = ((divider as u32) << 8) | if sdclk_enable { 1 } else { 0 };
        wr(b, REG_CLKCTL, arg);
        for _ in 0..10_000u32 {
            if rd(b, REG_CLKCTL) & 0x2 != 0 {
                // internal clock stable
                break;
            }
            core::hint::spin_loop();
        }
        wr(b, REG_CLKCTL, arg | 0x4); // SD clock enable
    }
    true
}

/// 发一条命令，等命令完成；返回响应（仅 48/136 位）
pub fn cmd(b: u64, idx: u8, arg: u32, resp: u16) -> Option<u32> {
    unsafe {
        // 清中断状态
        wr(b, REG_NORMAL_INT, 0xffff_ffff);
        wr(b, REG_ERR_INT, 0xffff_ffff);
        wr(b, REG_ARG, arg);
        let mut cr = ((idx as u16) << 8) | (resp as u16);
        if resp != CMD_RESP_NONE { cr |= 0x0018; } // CRC + index check
        wr(b, REG_CMD, cr as u32);
        for _ in 0..200_000u32 {
            let ni = rd(b, REG_NORMAL_INT);
            if ni & 0x1 != 0 {
                // command complete
                let r = rd(b, REG_RESP0);
                wr(b, REG_NORMAL_INT, ni);
                return Some(r);
            }
            if ni & 0x8000 != 0 {
                // error interrupt
                break;
            }
            core::hint::spin_loop();
        }
    }
    None
}

/// SDIO 探测：CMD5(IO_SEND_OP_COND)。返回 true 说明卡在 IO 模式下应答了
pub fn sdio_probe(b: u64) -> bool {
    // arg: 电压窗口 + 功能号 0
    cmd(b, 5, 0x00FF_FFFF, CMD_RESP_48).is_some()
}

pub fn status_text() -> &'static str {
    match probe() {
        Some((_, caps)) => {
            if caps & 0x0000_00ff >= 2 {
                "SDHCI 控制器在线（版本 ≥ 2）"
            } else {
                "SDHCI 控制器在线（版本 1）"
            }
        }
        None => "没有 SDHCI 控制器（QEMU virt 上没有 EMMC）",
    }
}


// ---------- SDHCI 块设备（树莓派真机 / QEMU raspi3b） ----------
static mut SD_READY: bool = false;
static mut SD_BASE: u64 = 0;
static mut SD_RCA: u32 = 0;
static mut SD_SECTORS: u64 = 0;

#[inline]
unsafe fn wr8(b: u64, off: u64, v: u8) {
    core::ptr::write_volatile((b + off) as *mut u8, v);
}

fn wait_bit(b: u64, off: u64, mask: u32, want: bool, timeout: u32) -> bool {
    unsafe {
        for _ in 0..timeout {
            let v = rd(b, off);
            if (v & mask != 0) == want { return true; }
            if v & 0x8000 != 0 { return false; }
            core::hint::spin_loop();
        }
    }
    false
}

fn cmd_ex(b: u64, idx: u8, arg: u32, resp: u16, data: bool, read: bool) -> Option<u32> {
    unsafe {
        wr(b, REG_NORMAL_INT, 0xffff_ffff);
        wr(b, REG_ERR_INT, 0xffff_ffff);
        wr(b, REG_ARG, arg);
        let mut cr = ((idx as u16) << 8) | (resp as u16);
        if resp != CMD_RESP_NONE { cr |= 0x0018; }
        if data { cr |= 0x0020; } // Data Present Select
        wr(b, REG_CMD, cr as u32);
        if !wait_bit(b, REG_NORMAL_INT, 0x1, true, 300_000) { return None; }
        let r = rd(b, REG_RESP0);
        wr(b, REG_NORMAL_INT, 0xffff_ffff);
        if data {
            let mask = if read { 0x10 } else { 0x20 }; // BRR / BWR
            if !wait_bit(b, REG_NORMAL_INT, mask, true, 500_000) { return None; }
            wr(b, REG_NORMAL_INT, mask);
        }
        Some(r)
    }
}

fn card_init(b: u64, rca: &mut u32) -> bool {
    unsafe {
        wr(b, REG_TIMEOUT, 0x0e);
        // 400 kHz 初始时钟：关时钟 → 分频 → 内部时钟稳定 → 开 SD 时钟
        wr(b, REG_CLKCTL, 0);
        wr(b, REG_CLKCTL, 0x0001);
        if !wait_bit(b, REG_CLKCTL, 0x2, true, 100_000) { return false; }
        wr(b, REG_CLKCTL, 0x0005);

        // CMD0：GO_IDLE_STATE
        if cmd_ex(b, 0, 0, CMD_RESP_NONE, false, false).is_none() { crate::println!("[SD] CMD0 失败"); return false; }
        // CMD8：VHS=0x1，check pattern 0xAA
        let r8 = match cmd_ex(b, 8, 0x1aa, CMD_RESP_48, false, false) { Some(v) => v, None => { crate::println!("[SD] CMD8 失败"); return false; } };
        if r8 & 0xff != 0xaa { crate::println!("[SD] CMD8 响应异常 {:08x}", r8); return false; }

        // ACMD41：CMD55 + CMD41，HCS=1，电压窗口 0x00ff8000
        let mut busy = false;
        for _ in 0..200 {
            if cmd_ex(b, 55, 0, CMD_RESP_48, false, false).is_none() { crate::println!("[SD] CMD55 失败"); return false; }
            let r = match cmd_ex(b, 41, 0x40ff_8000, CMD_RESP_48_BUSY, false, false) { Some(v) => v, None => { crate::println!("[SD] ACMD41 失败"); return false; } };
            if r & 0x8000_0000 != 0 { busy = true; break; }
        }
        if !busy { return false; }

        // CMD2 CID，CMD3 取 RCA
        if cmd_ex(b, 2, 0, CMD_RESP_136, false, false).is_none() { crate::println!("[SD] CMD2 失败"); return false; }
        let r3 = match cmd_ex(b, 3, 0, CMD_RESP_48, false, false) { Some(v) => v, None => { crate::println!("[SD] CMD3 失败"); return false; } };
        *rca = r3 >> 16;
        // CMD9 CSD，解析容量
        let csd0 = match cmd_ex(b, 9, (*rca as u32) << 16, CMD_RESP_136, false, false) { Some(_) => rd(b, REG_RESP0), None => { crate::println!("[SD] CMD9 失败"); return false; } };
        let csd1 = rd(b, REG_RESP1);
        let csd2 = rd(b, REG_RESP2);
        let mut sectors = 0u64;
        if csd0 & 0x3000_0000 == 0x4000_0000 {
            // CSD v2：C_SIZE[69:48]
            let c_size = (((csd1 & 0x0000_003f) << 16) | ((csd2 >> 16) & 0xffff)) as u64;
            sectors = (c_size + 1) * 1024;
        } else {
            // CSD v1：粗解析，只用于容量显示
            let c_size = ((csd1 >> 22) & 0xfff) as u64;
            let mult = ((csd1 >> 15) & 0x7) as u64;
            let read_bl = ((csd1 >> 8) & 0xf) as u64;
            if read_bl > 0 {
                sectors = (c_size + 1) * (1 << (mult + 2)) * ((1 << read_bl) / 512);
            }
        }
        SD_SECTORS = sectors;

        // CMD7 选中卡，CMD16 固定 512B 块
        if cmd_ex(b, 7, (*rca as u32) << 16, CMD_RESP_48_BUSY, false, false).is_none() { crate::println!("[SD] CMD7 失败"); return false; }
        if cmd_ex(b, 16, 512, CMD_RESP_48, false, false).is_none() { crate::println!("[SD] CMD16 失败"); return false; }
        wr(b, REG_BLKSIZE, 512);
        wr(b, REG_BLKCOUNT, 1);
        true
    }
}

pub fn init_block() -> bool {
    let b = match base() { Some(v) => v, None => { crate::println!("[SD] 无基址"); return false; } };
    crate::println!("[SD] 基址 {:#x} caps={:08x}", b, unsafe { rd(b, REG_CAPS) });
    if !reset(b) { crate::println!("[SD] reset 超时"); return false; }
    let mut rca = 0;
    if !card_init(b, &mut rca) { crate::println!("[SD] 卡初始化失败"); return false; }
    unsafe { SD_BASE = b; SD_RCA = rca; SD_READY = true; }
    crate::println!("[SD] 就绪 rca={:#x} sectors={}", rca, unsafe { SD_SECTORS });
    true
}

pub fn block_available() -> bool { unsafe { SD_READY } }
pub fn block_sectors() -> u64 { unsafe { SD_SECTORS } }

pub fn block_read(lba: u64, buf: &mut [u8]) -> bool {
    if unsafe { !SD_READY } || buf.len() > 512 { return false; }
    let b = unsafe { SD_BASE };
    unsafe {
        wr16(b, REG_BLKSIZE, 512);
        wr16(b, REG_BLKCOUNT, 1);
        wr16(b, REG_XFER, 0x0002 | 0x0008); // BCEN + read direction
        crate::println!("[SD-RD] lba={} len={} xfer={:04x}", lba, buf.len(), unsafe { rd(b, REG_XFER) });
        if cmd_ex(b, 17, lba as u32, CMD_RESP_48, true, true).is_none() { crate::println!("[SD-RD] CMD17 失败 int={:08x} err={:08x}", unsafe { rd(b, REG_NORMAL_INT) }, unsafe { rd(b, REG_ERR_INT) }); return false; }
        let w0 = rd(b, REG_BUF);
        crate::println!("[SD-RD] 首字={:08x}", w0);
        for i in 0..128usize {
            let w = rd(b, REG_BUF);
            let o = i * 4;
            if o + 4 <= buf.len() {
                buf[o..o+4].copy_from_slice(&w.to_le_bytes());
            }
        }
        if !wait_bit(b, REG_NORMAL_INT, 0x2, true, 500_000) { crate::println!("[SD-RD] TC 超时 int={:08x}", unsafe { rd(b, REG_NORMAL_INT) }); return false; } // TC
        wr(b, REG_NORMAL_INT, 0xffff_ffff);
        crate::println!("[SD-RD] ok");
        true
    }
}

pub fn block_write(lba: u64, buf: &[u8]) -> bool {
    if unsafe { !SD_READY } || buf.len() > 512 { return false; }
    let b = unsafe { SD_BASE };
    unsafe {
        wr16(b, REG_BLKSIZE, 512);
        wr16(b, REG_BLKCOUNT, 1);
        wr16(b, REG_XFER, 0x0002); // BCEN, write direction
        if cmd_ex(b, 24, lba as u32, CMD_RESP_48, true, false).is_none() { return false; }
        for i in 0..128usize {
            let mut w = 0u32;
            let o = i * 4;
            if o + 4 <= buf.len() {
                w = u32::from_le_bytes([buf[o], buf[o+1], buf[o+2], buf[o+3]]);
            }
            wr(b, REG_BUF, w);
        }
        if !wait_bit(b, REG_NORMAL_INT, 0x2, true, 500_000) { return false; } // TC
        wr(b, REG_NORMAL_INT, 0xffff_ffff);
        true
    }
}

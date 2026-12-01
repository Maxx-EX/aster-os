//! virtio-pci（modern，virtio 1.0）—— 只做 GPU 需要的哪几件事
//!
//! 为什么需要这一节：QEMU 的 `virt` 机器上，`-device virtio-gpu-device` 是 virtio-mmio，
//! 内核早期只认这一种。但真实虚拟机（UTM / VMware / Proxmox / 云厂商的 ARM 机器）
//! 给的是 **PCI 形态**的 virtio-gpu（`virtio-gpu-pci` / `virtio-vga`），
//! 于是内核找不到显卡 → 黑屏，只有串口。
//!
//! 这里补最小可用的 PCI 枚举 + virtio modern 寄存器组：
//!   ECAM 0x3f00_0000 起按 (bus,dev,fn) 直接读配置空间，找 vendor 0x1af4 的显示设备（device id 0x1050 modern / 0x1010 过渡）；
//!   扫 capability 链拿 VIRTIO_PCI_CAP（type 1=common / 2=notify / 4=device）；
//!   队列内存沿用 virtio.rs 的 Queue，只是把描述符地址写进 common cfg，notify 打 notify cfg。
#![allow(dead_code, static_mut_refs)]

use crate::virtio::{self, Avail, Desc, Queue, Used};

/// 运行时确定的 ECAM 基址（从 DTB 的 pci-host-ecam-generic 节点读出来）
static mut ECAM_BASE: u64 = 0x4010_0000_00;
static mut ECAM_SIZE: u64 = 0x0100_0000;

fn ecam_base() -> u64 {
    unsafe { ECAM_BASE }
}

/// 从设备树里找 PCIe ECAM 窗口，并把它挂进内核页表
pub fn init(dtb: u64) -> bool {
    let (base, size) = match ecam_from_dtb(dtb) {
        Some(v) => v,
        None => (unsafe { ECAM_BASE }, unsafe { ECAM_SIZE }),
    };
    crate::println!("[PCI] ECAM {:#x} + {:#x}", base, size);
    if !crate::mmu::map_high_device(base, size) {
        crate::println!("[PCI] ECAM 映射失败");
        return false;
    }
    unsafe {
        ECAM_BASE = base;
        ECAM_SIZE = size;
    }
    true
}

fn be32(p: u64) -> u32 {
    unsafe { u32::from_be(core::ptr::read_unaligned(p as *const u32)) }
}

fn dtb_str(off: u64) -> &'static str {
    let mut n = 0usize;
    loop {
        let c = unsafe { core::ptr::read_volatile((off + n as u64) as *const u8) };
        if c == 0 || n > 64 {
            break;
        }
        n += 1;
    }
    unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(off as *const u8, n)) }
}

/// 极简 FDT 遍历：只找 compatible 里带 "pci-host-ecam-generic" 的节点，取 reg 的头两格
fn ecam_from_dtb(dtb: u64) -> Option<(u64, u64)> {
    if dtb == 0 {
        return None;
    }
    let magic = be32(dtb);
    if magic != 0xd00d_feed {
        return None;
    }
    let struct_off = be32(dtb + 8) as u64;
    let strings_off = be32(dtb + 12) as u64;
    let mut p = dtb + struct_off;
    let mut depth = 0i32;
    let mut found_addr = 0u64;
    let mut found_size = 0u64;
    let mut in_target = false;
    let mut guard = 0u32;
    while guard < 4096 {
        guard += 1;
        let tok = be32(p);
        p += 4;
        match tok {
            1 => {
                // BEGIN_NODE：跳过节点名
                let mut n = 0u64;
                loop {
                    let c = unsafe { core::ptr::read_volatile((p + n) as *const u8) };
                    if c == 0 {
                        break;
                    }
                    n += 1;
                }
                p += (n + 4) & !3;
                depth += 1;
            }
            2 => {
                depth -= 1;
                if in_target && depth <= 0 {
                    return Some((found_addr, found_size));
                }
            }
            3 => {
                let len = be32(p) as u64;
                let name = dtb + strings_off + be32(p + 4) as u64;
                let val = p + 8;
                let pname = dtb_str(name);
                if pname == "compatible" {
                    let mut i = 0u64;
                    while i < len {
                        let s = dtb_str(val + i);
                        if s == "pci-host-ecam-generic" {
                            in_target = true;
                            depth = 1;
                        }
                        i += (s.len() as u64 + 4) & !3;
                    }
                } else if pname == "reg" && len >= 16 {
                    found_addr = ((be32(val) as u64) << 32) | be32(val + 4) as u64;
                    found_size = ((be32(val + 8) as u64) << 32) | be32(val + 12) as u64;
                    if in_target {
                        return Some((found_addr, found_size));
                    }
                }
                p = val + ((len + 3) & !3);
            }
            4 => {}
            9 => break,
            _ => break,
        }
    }
    None
}
const CAP_VIRTIO: u8 = 0x09;

pub const CFG_COMMON: u8 = 1;
pub const CFG_NOTIFY: u8 = 2;
pub const CFG_DEVICE: u8 = 4;

#[derive(Clone, Copy, Default)]
pub struct Cap {
    pub bar: u32,
    pub off: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Default)]
pub struct Dev {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub dev_id: u16,
    pub common: Cap,
    pub notify: Cap,
    pub notify_mul: u32,
    pub device: Cap,
}

#[inline]
fn r32(addr: u64) -> u32 {
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

#[inline]
fn w32(addr: u64, v: u32) {
    unsafe { core::ptr::write_volatile(addr as *mut u32, v) }
}

#[inline]
fn r16(addr: u64) -> u16 {
    unsafe { core::ptr::read_volatile(addr as *const u16) }
}

#[inline]
fn w16(addr: u64, v: u16) {
    unsafe { core::ptr::write_volatile(addr as *mut u16, v) }
}

#[inline]
fn r8(addr: u64) -> u8 {
    unsafe { core::ptr::read_volatile(addr as *const u8) }
}

#[inline]
fn w8(addr: u64, v: u8) {
    unsafe { core::ptr::write_volatile(addr as *mut u8, v) }
}

fn ecam(bus: u8, slot: u8, func: u8, off: u16) -> u64 {
    ecam_base() + (bus as u64) * 0x10_0000 + (slot as u64) * 0x8000 + (func as u64) * 0x1000 + (off as u64 & 0xfff)
}

fn bar_addr(bus: u8, slot: u8, func: u8, bar: u32) -> u64 {
    let off = 0x10 + (bar as u16) * 4;
    let lo = r32(ecam(bus, slot, func, off));
    if lo & 0x4 != 0 {
        // 64 位 BAR：高位在下一个 BAR 槽
        let hi = r32(ecam(bus, slot, func, off + 4));
        ((hi as u64) << 32) | ((lo as u64) & 0xffff_fff0)
    } else {
        (lo as u64) & 0xffff_fff0
    }
}

/// 扫 PCI 总线 0，找一块 virtio 显示设备（GPU 0x1045 / 过渡期 0x1005）
pub fn find_gpu() -> Option<Dev> {
    let mut slot = 0u8;
    while slot < 32 {
        let mut func = 0u8;
        while func < 8 {
            let vid = r16(ecam(0, slot, func, 0));
            let did = r16(ecam(0, slot, func, 2));
            if vid != 0xffff && slot < 3 {
                crate::println!("[PCI] {:02x}:{:02x}.{} {:04x}:{:04x}", 0, slot, func, vid, did);
            }
            if vid == 0x1af4 && (did == 0x1050 || did == 0x1010) {
                if let Some(d) = probe(slot, func, did) {
                    return Some(d);
                }
            }
            // 只扫单功能设备即可：显卡不会多 function
            if func == 0 {
                let hdr = r8(ecam(0, slot, func, 0x0e));
                if hdr & 0x80 == 0 {
                    break;
                }
            }
            func += 1;
        }
        slot += 1;
    }
    None
}

fn probe(slot: u8, func: u8, did: u16) -> Option<Dev> {
    let mut dev = Dev {
        bus: 0,
        slot,
        func,
        dev_id: did,
        ..Default::default()
    };
    let mut cap_ptr = (r8(ecam(0, slot, func, 0x34)) & 0xfc) as u16;
    let mut guard = 0u32;
    while cap_ptr != 0 && guard < 32 {
        guard += 1;
        let id = r8(ecam(0, slot, func, cap_ptr));
        if id == CAP_VIRTIO {
            let ty = r8(ecam(0, slot, func, cap_ptr + 3));
            let bar = r8(ecam(0, slot, func, cap_ptr + 4)) as u32;
            let off = r32(ecam(0, slot, func, cap_ptr + 8));
            let len = r32(ecam(0, slot, func, cap_ptr + 12));
            let c = Cap { bar, off, len };
            match ty {
                CFG_COMMON => dev.common = c,
                CFG_NOTIFY => {
                    dev.notify = c;
                    dev.notify_mul = r32(ecam(0, slot, func, cap_ptr + 16));
                }
                CFG_DEVICE => dev.device = c,
                _ => {}
            }
        }
        cap_ptr = (r8(ecam(0, slot, func, cap_ptr + 1)) & 0xfc) as u16;
    }
    if dev.common.len == 0 || dev.notify.len == 0 {
        return None;
    }
    Some(dev)
}

impl Dev {
    fn common(&self) -> u64 {
        bar_addr(self.bus, self.slot, self.func, self.common.bar) + self.common.off as u64
    }
    fn notify(&self, q: u16) -> u64 {
        let base = bar_addr(self.bus, self.slot, self.func, self.notify.bar) + self.notify.off as u64;
        base + (q as u64) * (self.notify_mul as u64)
    }
    pub fn config(&self) -> u64 {
        bar_addr(self.bus, self.slot, self.func, self.device.bar) + self.device.off as u64
    }

    /// -kernel 直接启动时没有 UEFI 固件替我们分配 BAR（实测 BAR 全是 0，
    /// 写 common cfg 全落到地址 0，设备当然拒绝 FEATURES_OK）。
    /// 这里自己按 size 从 PCIe MMIO 窗口里切一块，并把 memory decode 打开。
    fn program_bars(&self) {
        let mut alloc: u64 = 0x1000_0000;
        let mut bar = 0u32;
        while bar < 6 {
            let off = 0x10 + bar * 4;
            let a = ecam(self.bus, self.slot, self.func, off as u16);
            let orig_lo = r32(a);
            if orig_lo == 0 || orig_lo == 0xffff_ffff {
                bar += 1;
                continue;
            }
            let is64 = orig_lo & 0x4 != 0;
            w32(a, 0xffff_ffff);
            let mut mask: u64 = (r32(a) & 0xffff_fff0) as u64;
            if is64 {
                let hi = ecam(self.bus, self.slot, self.func, (off + 4) as u16);
                w32(hi, 0xffff_ffff);
                mask |= ((r32(hi) as u64) << 32) & 0xffff_ffff_0000_0000u64;
            }
            w32(a, orig_lo);
            let size = if mask == 0 { 0x1000 } else { (!mask & 0xffff_ffff_ffff_ffffu64).wrapping_add(1) };
            if size == 0 || size > 0x0100_0000 {
                bar += if is64 { 2 } else { 1 };
                continue;
            }
            alloc = (alloc + size - 1) & !(size - 1);
            w32(a, (alloc & 0xffff_ffff) as u32);
            if is64 {
                w32(ecam(self.bus, self.slot, self.func, (off + 4) as u16), (alloc >> 32) as u32);
            }
            crate::println!("[GPU-PCI] BAR{} <- {:#x} size={:#x} {}", bar, alloc, size, if is64 { "64bit" } else { "32bit" });
            alloc += size;
            bar += if is64 { 2 } else { 1 };
        }
        // 打开 Memory Space（command bit1）+ Bus Master(bit2)
        let cmd = r16(ecam(self.bus, self.slot, self.func, 0x04));
        w16(ecam(self.bus, self.slot, self.func, 0x04), cmd | 0x6);
    }

    /// 复位 + 特性协商 + 给 queue 0 挂上描述符环
    pub fn setup(&self, desc: *mut Desc, avail: *mut Avail, used: *mut Used, qsize: u16) -> bool {
        self.program_bars();
        let c = self.common();
        // 1) reset
        w8(c + 0x14, 0);
        let mut spins = 0u32;
        while r8(c + 0x14) != 0 && spins < 1_000_000 {
            spins += 1;
            core::hint::spin_loop();
        }
        crate::println!("[GPU-PCI] common bar={} off={:#x} len={:#x} notify bar={} off={:#x} mul={}",
            self.common.bar, self.common.off, self.common.len, self.notify.bar, self.notify.off, self.notify_mul);
        // 2) ACK + DRIVER
        w8(c + 0x14, virtio::STATUS_ACK as u8);
        w8(c + 0x14, (virtio::STATUS_ACK | virtio::STATUS_DRIVER) as u8);
        // 3) 只要 2D：低 32 位一个特性都不要，但 modern PCI 设备强制要求
        //    VIRTIO_F_VERSION_1（bit 32），不协商它会直接拒绝 FEATURES_OK
        w32(c + 0x08, 0);
        w32(c + 0x0c, 0);
        w32(c + 0x08, 1);
        w32(c + 0x0c, 1);
        w8(c + 0x14, (virtio::STATUS_ACK | virtio::STATUS_DRIVER | virtio::STATUS_FEATURES_OK) as u8);
        crate::println!("[GPU-PCI] status={:#x} devfeat0={:#x} devfeat1={:#x}", r8(c + 0x14), {
            w32(c + 0x00, 0); r32(c + 0x04)
        }, {
            w32(c + 0x00, 1); r32(c + 0x04)
        });
        if r8(c + 0x14) & virtio::STATUS_FEATURES_OK as u8 == 0 {
            crate::println!("[GPU-PCI] 设备拒绝 FEATURES_OK");
            return false;
        }
        // 4) queue 0
        w16(c + 0x16, 0);
        let maxq = r16(c + 0x18);
        if maxq < qsize {
            crate::println!("[GPU-PCI] 队列太小 {}", maxq);
            return false;
        }
        w16(c + 0x18, qsize);
        w32(c + 0x20, (desc as u64 & 0xffff_ffff) as u32);
        w32(c + 0x24, (desc as u64 >> 32) as u32);
        w32(c + 0x28, (avail as u64 & 0xffff_ffff) as u32);
        w32(c + 0x2c, (avail as u64 >> 32) as u32);
        w32(c + 0x30, (used as u64 & 0xffff_ffff) as u32);
        w32(c + 0x34, (used as u64 >> 32) as u32);
        w16(c + 0x1c, 1);
        w8(c + 0x14, (virtio::STATUS_ACK | virtio::STATUS_DRIVER | virtio::STATUS_FEATURES_OK | virtio::STATUS_DRIVER_OK) as u8);
        let st = r8(c + 0x14);
        if st & virtio::STATUS_DRIVER_OK as u8 == 0 {
            crate::println!("[GPU-PCI] DRIVER_OK 失败 status={:#x}", st);
            return false;
        }
        true
    }

    pub fn kick(&self, q: u16) {
        w16(self.notify(q), q);
    }
}

/// 供 virtio_gpu 复用：把一个 PCI GPU 接上，返回可用于 notify 的设备
pub fn attach_gpu(q: &mut Queue, ring: *mut u8, qsize: u16) -> Option<Dev> {
    let d = find_gpu()?;
    crate::println!("[GPU-PCI] 找到 virtio-gpu pci {:02x}:{:02x}.{} id={:#x}", d.bus, d.slot, d.func, d.dev_id);
    unsafe {
        let desc = ring as *mut Desc;
        let avail = ring.add(qsize as usize * core::mem::size_of::<Desc>()) as *mut Avail;
        let used = ring.add(4096) as *mut Used;
        virtio::barrier();
        q.bind(desc, avail, used, qsize);
    }
    if !d.setup(unsafe { ring as *mut Desc }, unsafe { ring.add(qsize as usize * core::mem::size_of::<Desc>()) as *mut Avail }, unsafe { ring.add(4096) as *mut Used }, qsize) {
        return None;
    }
    Some(d)
}

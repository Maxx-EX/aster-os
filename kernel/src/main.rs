// Aster Kernel — 星芒
// 主语言 Rust（内存安全部分：内存管理、命令行、异常处理）
// C 侧负责密码学常量与哈希复算（见 c/ 目录）
#![no_std]
#![no_main]
#![allow(static_mut_refs)]

mod version;
mod roots;
mod cursor;
mod exceptions;
mod ex3;
mod elf;
mod power;
mod settings;
mod theme;
mod formats;
mod widgets;
mod appwin;
mod uilab;
mod fb;
mod frame;
mod font;
mod font_ui;
mod icons;
mod gic;
mod input;
mod mmu;
mod blk;
mod bootanim;
mod board;
mod mailbox;
mod disk;
mod cache;
mod afs;
mod vfs;
mod zip;
mod inflate;
mod dex;
mod dl;
mod dlkey;
mod dynlink;
mod apkcanvas;
mod kb;
mod usb;
mod tty;
mod xce;
mod update;
mod crash;

/// 内嵌的原生程序（XCE）：构建时由 tools/mkxce.py 打包
pub static XCE_DEMO: &[u8] = include_bytes!("../../assets/xce/demo.xce");
/// 更新包样例（AUP）：`update check` 默认校验这一份
pub static UPD_DEMO: &[u8] = include_bytes!("../../assets/upd/update.aup");
mod net;
mod bigint;
mod p256;
mod gcm;
mod der;
mod x509;
mod tls;
mod tls_conn;
mod tls_vec;
mod tls_chain;
mod sdhci;
mod wifi;
mod pkgidx;
mod html;
mod auth;
mod img;
mod web;
mod rtc;
mod sched;
mod shell;
mod task;
mod term;
mod ui;
mod timer;
mod uart;
mod virtio;
mod virtio_gpu;
mod virtio_pci;

use core::arch::global_asm;
use core::panic::PanicInfo;

global_asm!(include_str!("boot.S"));

#[repr(C)]
pub struct BootInfo {
    pub magic: u64,
    pub dtb: u64,
    pub payload_base: u64,
    pub payload_size: u64,
    pub image_hash: [u8; 32],
    pub image_mac: [u8; 32],
    pub ex3: [u8; 32],
    pub avp_elapsed_us: u32,
    pub trusted: u32,
}

extern "C" {
    fn aster_c_hash_image(base: u64, len: u64, out: *mut u8);
    fn aster_c_ct_eq(a: *const u8, b: *const u8, n: u64) -> i32;
    fn aster_c_tag() -> *const u8;
}

const ASTER_BOOT_MAGIC: u64 = 0x4153_5445_524B_4552; // "ASTERKER"

fn banner() {
    println!();
    match crate::rtc::local() {
        Some((y, mo, d, h, mi, _s)) => {
            println!("  {} ARM64   {:04}-{:02}-{:02} {:02}:{:02} CST", crate::version::FULL, y, mo, d, h, mi)
        }
        None => println!("  {} ARM64", crate::version::FULL),
    }
}

/// 链式校验：引导器算过一遍摘要，内核再独立算一遍，两者必须一致。
/// 这样即使引导器被削弱，内核也会发现镜像在跳转后被改过。
fn chain_check(info: &BootInfo) -> bool {
    let mut h = [0u8; 32];
    unsafe {
        aster_c_hash_image(info.payload_base, info.payload_size, h.as_mut_ptr());
        aster_c_ct_eq(h.as_ptr(), info.image_hash.as_ptr(), 32) == 1
    }
}

/// EX3 校验：内核自己内嵌的那份 EX3，必须和引导器校验通过后传下来的完全一致。
/// EX3 由只有构建机持有的 K 派生，内核无法自己生成，只能比对 ——
/// 所以它是"防镜像混搭"的第三道关：换了内核，EX3 就对不上。
fn ex3_check(info: &BootInfo) -> bool {
    unsafe { aster_c_ct_eq(ex3::EX3.as_ptr(), info.ex3.as_ptr(), 32) == 1 }
}

fn hex32(v: &[u8; 32]) -> &'static str {
    // 只在出错路径用，简单拼成静态缓冲即可
    unsafe {
        static mut BUF: [u8; 65] = [0; 65];
        const H: &[u8; 16] = b"0123456789abcdef";
        for i in 0..32 {
            BUF[i * 2] = H[(v[i] >> 4) as usize];
            BUF[i * 2 + 1] = H[(v[i] & 0xF) as usize];
        }
        BUF[64] = 0;
        core::str::from_utf8_unchecked(&BUF[..64])
    }
}

#[no_mangle]
pub extern "C" fn kernel_main(bi: *const BootInfo) -> ! {
    uart::init();
    banner();

    if bi.is_null() {
        println!("[KERNEL] 引导器没有传 bootinfo，停机。");
        loop {
            unsafe { core::arch::asm!("wfe") };
        }
    }

    let info = unsafe { &*bi };

    if info.magic != ASTER_BOOT_MAGIC {
        println!("[KERNEL] bootinfo magic 不正确: {:#x}", info.magic);
        loop {
            unsafe { core::arch::asm!("wfe") };
        }
    }

    println!("[KERNEL] bootinfo magic  OK");
    println!("[KERNEL] 内核载入地址 {:#x}，大小 {} bytes", info.payload_base, info.payload_size);

    // 先装异常向量，后面任何一步出错都能看到现场
    exceptions::init();
    println!("[KERNEL] 异常向量表 已装载");

    println!("[KERNEL] 开始链式校验（C 侧 SHA-256）...");
    let ok = chain_check(info);
    println!("[KERNEL] 链式校验返回: ok={}", ok);
    println!(
        "[KERNEL] 链式校验（内核侧独立复算）: {}",
        if ok { "PASS" } else { "FAIL" }
    );

    // EX3：原创校验值，必须与引导器传下来的一致
    let ex3_ok = ex3_check(info);
    print!("[KERNEL] EX3 原创校验值 {} : ", ex3::EX3_TAG);
    println!("{}", if ex3_ok { "PASS" } else { "FAIL" });
    if !ex3_ok {
        println!("[KERNEL] EX3 不一致 —— 内核与引导器不是同一次构建，拒绝接管。");
        println!("[KERNEL] 内核 EX3 = {}", hex32(&ex3::EX3));
        println!("[KERNEL] 引导器 EX3 = {}", hex32(&info.ex3));
        loop {
            unsafe { core::arch::asm!("wfe") };
        }
    }

    mmu::init();
    println!("[KERNEL] MMU 已开启（L1/L2/L3 三级页表，用户段 4KiB 页）");

    // PCIe ECAM 在 QEMU virt 上落在 4 GiB 以上，必须先把窗口映射好再谈枚举
    virtio_pci::init(info.dtb);

    gic::init();
    timer::allow_el0_counter();
    println!("[KERNEL] GICv2 已初始化，PPI 30（EL1 物理定时器）作为调度时基");

    if input::init() {
        println!("[IN] virtio-input 键盘已就绪（事件缓冲 8 个，字符环 128 字节）");
    } else {
        println!("[IN] 未找到 virtio-keyboard 设备（可用串口输入）");
    }
    if input::mouse_available() {
        let (mx, my) = input::mouse_pos();
        println!("[IN] virtio-input 鼠标已就绪，光标在 ({}, {})", mx, my);
    }

    if net::init() {
        let m = net::mac();
        println!(
            "[NET] virtio-net 已就绪  MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            m[0], m[1], m[2], m[3], m[4], m[5]
        );
        // NET-4：先试 DHCP，失败就沿用 slirp 的静态约定（10.0.2.15/2）
        if net::dhcp_acquire(800) {
            let ip = net::ip();
            let gw = net::gw();
            let dns = net::dns();
            println!(
                "[NET] DHCP 租约  IP {}.{}.{}.{}/24  GW {}.{}.{}.{}  DNS {}.{}.{}.{}",
                ip[0], ip[1], ip[2], ip[3], gw[0], gw[1], gw[2], gw[3], dns[0], dns[1], dns[2], dns[3]
            );
        } else {
            let ip = net::ip();
            println!(
                "[NET] DHCP 没回应，沿用静态 IP {}.{}.{}.{}/24  GW 10.0.2.2  DNS 10.0.2.3",
                ip[0], ip[1], ip[2], ip[3]
            );
        }
    } else {
        println!("[NET] 未找到 virtio-net 设备（启动时是否带了 -device virtio-net-device？）");
        // 诊断槽位表放到 `net` 命令里按需查看，启动时不要刷屏
        // virtio::dump_slots();
    }

    if blk::init() {
        if blk::is_sd() {
            println!(
                "[BLK] SDHCI 块设备已就绪  {} 扇区 / {} MiB",
                blk::sectors(),
                blk::sectors() * 512 / (1024 * 1024)
            );
        } else {
            println!(
                "[BLK] virtio-blk 已就绪  {} 扇区 / {} MiB",
                blk::sectors(),
                blk::sectors() * 512 / (1024 * 1024)
            );
        }
    } else {
        println!("[BLK] 未找到块设备（virtio-blk 或 SDHCI）");
    }

    frame::init();
    timer::mark_boot();

    println!(
        "[KERNEL] 板级 {}  加载 {:#x}  内核 {:#x}  AVP={}",
        board::ACTIVE.name,
        board::ACTIVE.boot_load,
        board::ACTIVE.kernel_load,
        if board::ACTIVE.has_avp { "有" } else { "无" }
    );

    if fb::init() {
        println!(
            "[KERNEL] 图形输出已就绪：{}x{} XRGB8888  绘制缓冲 @{:#x}  上屏 {:#x}",
            fb::width(),
            fb::height(),
            fb::base_addr(),
            fb::real_addr()
        );
        println!("[BOOT] 开机动画 2.4s（星芒生长 → 归位），shell 里 bootanim 可重播");
        if crate::board::ACTIVE.usb.is_some() {
            match crate::usb::init() {
                crate::usb::Status::Ready => println!("[USB] DWC2 主机就绪：端口已复位并完成枚举"),
                crate::usb::Status::Idle => println!("[USB] DWC2 主机已配置，端口空闲（没插键鼠）"),
                crate::usb::Status::NoResponse => {
                    println!("[USB] {:#x} 上的 DWC2 无响应（QEMU 的 raspi 没建 USB 模型）", crate::board::ACTIVE.usb.unwrap_or(0))
                }
                crate::usb::Status::NoController => println!("[USB] 此板无 DWC2 控制器"),
            }
        }
        bootanim::play();
    } else {
        println!("[KERNEL] 未检测到 ramfb 设备，本次仅串口输出");
        fb::dump_fwcfg();
    }

    shell::set_info(shell::SysInfo {
        payload_base: info.payload_base,
        payload_size: info.payload_size,
        dtb: info.dtb,
        hash_ok: ok,
        ex3_ok,
        avp_us: info.avp_elapsed_us,
        boot_trusted: info.trusted == 1,
    });

    let tag = ex3::EX3_TAG;
    fb::cache_wall(&tag[tag.len().saturating_sub(8)..]);
    // 开机动画可能在 BACK / 壁纸缓存里留下字与框：重建缓存 + 抹净后台，再画桌面
    fb::recache_wall();
    fb::wipe_back();
    crate::cursor::forget();
    shell::render_dashboard();
    // P5-6f：把格式表与包索引导出成 AFS 文本（应用窗终端 aterm 的 formats / pkg 读它）
    if crate::blk::available() {
        let _ = crate::formats::export_afs();
        let _ = crate::shell::pkg_doc();
    }
    crate::auth::init();
    let _ = crate::auth::load_from_disk();
    crate::settings::load_dev_mode();
    shell::run()
}

#[panic_handler]
fn panic(p: &PanicInfo) -> ! {
    let sp: u64;
    let lr: u64;
    unsafe {
        core::arch::asm!("mov {}, sp", out(reg) sp);
        core::arch::asm!("mov {}, x30", out(reg) lr);
    }
    let mut note = [0u8; 96];
    let mut used = 0usize;
    if let Some(loc) = p.location() {
        let file = loc.file();
        let f = file.rsplit('/').next().unwrap_or(file);
        used = push_str(&mut note, used, f);
        used = push_str(&mut note, used, ":");
        used = push_num(&mut note, used, loc.line() as u64);
    }
    if let Some(msg) = p.message().as_str() {
        used = push_str(&mut note, used, "  ");
        used = push_str(&mut note, used, msg);
    }
    let note_s = core::str::from_utf8(&note[..used]).unwrap_or("panic");
    println!("!!! ASTER 内核 panic !!!");
    crash::show("KERNEL PANIC", "内核已停机，关机后重新开机", note_s,
        &[("SP", sp), ("LR", lr), ("ESR", read_esr()), ("FAR", read_far()), ("SPSR", read_spsr()), ("TTBR0", read_ttbr0())])
}

fn push_str(buf: &mut [u8; 96], mut at: usize, s: &str) -> usize {
    for b in s.bytes() {
        if at + 1 >= buf.len() { break; }
        buf[at] = b;
        at += 1;
    }
    at
}

fn push_num(buf: &mut [u8; 96], mut at: usize, mut v: u64) -> usize {
    let mut tmp = [0u8; 20];
    let mut n = 0;
    if v == 0 { tmp[0] = b'0'; n = 1; }
    while v > 0 { tmp[n] = b'0' + (v % 10) as u8; v /= 10; n += 1; }
    while n > 0 { if at + 1 >= buf.len() { break; } buf[at] = tmp[n - 1]; at += 1; n -= 1; }
    at
}

fn read_esr() -> u64 { let v: u64; unsafe { core::arch::asm!("mrs {}, esr_el1", out(reg) v) }; v }
fn read_far() -> u64 { let v: u64; unsafe { core::arch::asm!("mrs {}, far_el1", out(reg) v) }; v }
fn read_spsr() -> u64 { let v: u64; unsafe { core::arch::asm!("mrs {}, spsr_el1", out(reg) v) }; v }
fn read_ttbr0() -> u64 { let v: u64; unsafe { core::arch::asm!("mrs {}, ttbr0_el1", out(reg) v) }; v }

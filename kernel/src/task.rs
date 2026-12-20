// Aster Kernel — 用户态任务与调度启动（阶段二·抢占）
//
// run  ：把同一份用户程序装进槽 A、槽 B，登记两个任务，开定时器，切 EL0。
//        之后 CPU 每 2 ms 被定时器打断一次，调度器在陷阱帧上换人 ——
//        这就是"一个死循环程序不会锁死整机"的底气。
// runf ：单任务，故意越权读内核地址，验证隔离。
use crate::{exceptions, mmu, sched, timer};

include!(concat!(env!("OUT_DIR"), "/user_image.rs"));

use core::sync::atomic::{AtomicBool, Ordering};

/// 用户程序优先从 AsterFS 读（`tools/mkafs.py` 把 build/user/*.bin 打进镜像根目录），
/// 盘不在/文件没了才退回内核里那份内嵌副本 —— 这样 QEMU 不带盘也照样能跑测试。
static FROM_DISK: AtomicBool = AtomicBool::new(false);

struct PBuf(core::cell::UnsafeCell<[u8; 262144]>);
unsafe impl Sync for PBuf {}
static PBUF: PBuf = PBuf(core::cell::UnsafeCell::new([0u8; 262144]));

/// 已装载共享库的原始字节（dlsym 要按 .dynsym 查符号，不能只留页）
/// 两个槽 = 同一任务可以同时驻留两个 .so（槽 0 库区 0x4442_5000、槽 1 0x4443_0000）
struct SoBuf(core::cell::UnsafeCell<[u8; 32768]>);
unsafe impl Sync for SoBuf {}
static SO_BUF0: SoBuf = SoBuf(core::cell::UnsafeCell::new([0u8; 32768]));
static SO_BUF1: SoBuf = SoBuf(core::cell::UnsafeCell::new([0u8; 32768]));
static SO_BUF2: SoBuf = SoBuf(core::cell::UnsafeCell::new([0u8; 32768]));
static SO_BUF3: SoBuf = SoBuf(core::cell::UnsafeCell::new([0u8; 32768]));
const SO_SLOTS: usize = 4;
static SO_LEN: [core::sync::atomic::AtomicUsize; SO_SLOTS] = [
    core::sync::atomic::AtomicUsize::new(0),
    core::sync::atomic::AtomicUsize::new(0),
    core::sync::atomic::AtomicUsize::new(0),
    core::sync::atomic::AtomicUsize::new(0),
];
static SO_USED: [core::sync::atomic::AtomicBool; SO_SLOTS] = [
    core::sync::atomic::AtomicBool::new(false),
    core::sync::atomic::AtomicBool::new(false),
    core::sync::atomic::AtomicBool::new(false),
    core::sync::atomic::AtomicBool::new(false),
];
/// 上一次 dlopen 看到的一级页表物理地址；变了说明换了任务/exec，库表要重来

fn so_buf(slot: usize) -> &'static mut [u8] {
    unsafe {
        let p = match slot {
            0 => SO_BUF0.0.get(),
            1 => SO_BUF1.0.get(),
            2 => SO_BUF2.0.get(),
            _ => SO_BUF3.0.get(),
        };
        &mut *p
    }
}

pub fn libs_reset() {
    reset_libs();
}

fn reset_libs() {
    crate::dynlink::clear_exports();
    for i in 0..SO_SLOTS {
        SO_USED[i].store(false, Ordering::SeqCst);
        SO_LEN[i].store(0, Ordering::SeqCst);
    }
}

fn pick(disk: &str, emb: &'static [u8], emb_size: usize) -> (&'static [u8], usize) {
    let buf = unsafe { &mut *PBUF.0.get() };
    if emb_size != 0 {
        if let Ok(n) = crate::afs::read_file(disk, buf) {
            if n > 0 {
                FROM_DISK.store(true, Ordering::Relaxed);
                crate::println!("[TASK] 程序来源：磁盘 {}（{} 字节）", disk, n);
                return (&buf[..n], n);
            }
        }
        crate::println!("[TASK] 程序来源：内核内嵌 {}（盘上没有）", disk);
    }
    (emb, emb_size)
}

/// 新建地址空间并把程序装进去
fn make_space(bin: &[u8], size: usize) -> Result<mmu::Space, &'static str> {
    if size == 0 {
        return Err("内核构建时没有内嵌该用户程序（先 make user）");
    }
    let sp = mmu::new_space().ok_or("页帧分配器耗尽（池 128 MiB）")?;
    mmu::load_image(&sp, bin)?;
    Ok(sp)
}

/// 两个任务 + 定时器抢占
pub fn run_two() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("hello", USER_HELLO, USER_HELLO_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("hello", USER_HELLO, USER_HELLO_SIZE); make_space(b, n)? };

    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }

    crate::println!(
        "[TASK] 已登记 {} 个任务，时间片 {} ms（GICv2 PPI 30）",
        sched::count(),
        timer::SLICE_MS
    );
    let (used, total, bytes) = crate::frame::stats();
    crate::println!(
        "[MM] 页帧池 {} / {} 页已用（{} KiB），每个任务 6 页起步（数据/栈按需长）",
        used, total, bytes / 1024
    );
    crate::println!("[TASK] 切换 EL0 —— 两个任务 VA 相同、物理页不同，靠换 TTBR0 隔离");

    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// 抢占验证：槽 A 放纯计算任务（不调 syscall），槽 B 放打印任务。
/// 如果 B 的钱印落在 A 的 BUSY start / BUSY end 之间，说明抢占真的在发生。
pub fn run_preempt_test() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("busy", USER_BUSY, USER_BUSY_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("hello", USER_HELLO, USER_HELLO_SIZE); make_space(b, n)? };

    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[TASK] 任务 A = 纯计算（无 syscall），任务 B = 打印任务，观察输出顺序");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// 单任务越权演示
pub fn run_fault() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("fault", USER_FAULT, USER_FAULT_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[TASK] 装载越权样本，切 EL0 执行 ld 0x40400000");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}


/// 地址空间隔离验证：两个任务写同一个虚拟地址，看会不会互相覆盖
pub fn run_iso() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("iso", USER_ISO, USER_ISO_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("iso", USER_ISO, USER_ISO_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[ISO] 两个任务写同一 VA 0x4440_2200，各自读回：'.' = 隔离成功，'X' = 串了");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}


/// 浮点上下文验证：两个任务各持一个 d0，被抢占后看是否仍属于自己
pub fn run_fp() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("fp", USER_FP, USER_FP_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("fp", USER_FP, USER_FP_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[FP] 两个任务各持一个 d0（1.5 / 2.5），被抢占后比较：'.' = 没串，'X' = 串了");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}


/// W^X 验证：从 EL0 写自己的代码页，应当被页表权限拦下
pub fn run_wx() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("wx", USER_WX, USER_WX_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[WX] 代码页 AP=0b10（EL0 只读），试着 store 进去看会不会被拦");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}


/// sched_yield 验证：两个任务每打印一行就让出，输出应严格交替
pub fn run_yield() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("yield", USER_YIELD, USER_YIELD_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("yield", USER_YIELD, USER_YIELD_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[YIELD] 两个任务各打印 8 行、每行后 sched_yield，期望 Y1 Y2 严格交替");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// 单任务：走 fd 系统调用读文件，验证 VFS 的 open/read/close
pub fn run_file() -> Result<u64, &'static str> {
    sched::reset();
    let s = { let (b, n) = pick("file", USER_FILE, USER_FILE_SIZE); make_space(b, n)? };
    if sched::spawn(s).is_none() {
        return Err("任务表已满");
    }
    crate::vfs::reset();
    crate::println!(
        "[VFS] fd 表 {} 槽就绪（0/1/2 留给标准流），切 EL0 执行 openat → read → close",
        crate::vfs::MAX_FD
    );
    timer::arm();
    mmu::activate(&s);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// 从内存里的 ELF 起一个任务（`elf <名字>` 用它，P4-1）
/// AsterLibc 冒烟：内嵌的 libcdemo ELF（盘上没有也能跑）
pub fn run_libcdemo() -> Result<u64, &'static str> {
    if USER_LIBCDEMO_SIZE == 0 {
        return Err("内核构建时没有内嵌 libcdemo（先 make build/user/libcdemo.elf）");
    }
    run_elf_named(USER_LIBCDEMO, "libcdemo")
}

pub fn run_elf(bytes: &[u8]) -> Result<u64, &'static str> {
    run_elf_named(bytes, "elfdemo")
}

pub fn run_elf_named(bytes: &[u8], name: &str) -> Result<u64, &'static str> {
    if bytes.is_empty() {
        return Err("文件是空的");
    }
    sched::reset();
    let mut sp = mmu::new_space().ok_or("页帧分配器耗尽（池 128 MiB）")?;
    let entry = mmu::load_elf(&mut sp, bytes)?;
    let id = sched::spawn(sp).ok_or("任务表已满")?;
    sched::set_name(id, display_name(name));
    crate::println!("[ELF] 装进新地址空间（entry {:#x}），切 EL0", entry);
    timer::arm();
    mmu::activate(&sp);
    let code = go_user(entry);
    Ok(code)
}

fn display_name(name: &str) -> &str {
    let base = name.rsplit('/').next().unwrap_or(name);
    base.strip_suffix(".asp").unwrap_or(base)
}

/// 从内存里的用户程序镜像直接起一个任务（`load` 用它把盘上的 .bin 跑起来）。
/// 与 run_xxx 的区别只有一个：字节从文件系统来，不再来自 include_bytes!。
/// 进 EL0 的统一入口：先记下内核主栈，再把 SP_EL1 切到本任务自己的内核栈。
/// 任务全部结束时 `aster_task_end` 用这份主栈指针 ret 回 shell。
fn go_user_args(entry: u64, args: u64, len: u64) -> u64 {
    let ksp: u64;
    unsafe { core::arch::asm!("mov {}, sp", out(reg) ksp) };
    exceptions::enter_user_state_args(entry, mmu::user_va::STACK_TOP, ksp, args, len)
}

fn go_user(entry: u64) -> u64 {
    let ksp: u64;
    unsafe { core::arch::asm!("mov {}, sp", out(reg) ksp) };
    exceptions::enter_user_state(entry, mmu::user_va::STACK_TOP, ksp)
}

/// 阻塞/唤醒验证：两个任务各 sleep(30ms) 三轮。
pub fn run_fork() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("fork", USER_FORK, USER_FORK_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[FORK] 父进程先跑，fork 后父子各在自己的栈上写值");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// execve：把当前任务的地址空间整体换成按名字读到的程序。
/// 不创建新任务、不换 pid —— 就是"这个进程自己变成了另一个程序"。
/// 内嵌用户程序按名字查表（盘没带/读不到时的后备）
fn embed_lookup(name: &str) -> Option<&'static [u8]> {
    let pair: (&'static [u8], usize) = match name {
        "hello" => (USER_HELLO, USER_HELLO_SIZE),
        "fork" => (USER_FORK, USER_FORK_SIZE),
        "cow" => (USER_COW, USER_COW_SIZE),
        "slp" => (USER_SLP, USER_SLP_SIZE),
        "execd" => (USER_EXECD, USER_EXECD_SIZE),
        "waitz" => (USER_WAITZ, USER_WAITZ_SIZE),
        "thrd" => (USER_THRD, USER_THRD_SIZE),
        "fault" => (USER_FAULT, USER_FAULT_SIZE),
        "busy" => (USER_BUSY, USER_BUSY_SIZE),
        "fp" => (USER_FP, USER_FP_SIZE),
        "wx" => (USER_WX, USER_WX_SIZE),
        "ls" => (USER_LS, USER_LS_SIZE),
        "cat" => (USER_CAT, USER_CAT_SIZE),
        "echo" => (USER_ECHO, USER_ECHO_SIZE),
        "sotest" => (USER_SOTEST, USER_SOTEST_SIZE),
        "libdemo.so" => (USER_LIBDEMO, USER_LIBDEMO_SIZE),
        "ld-aster.so" => (USER_LDASTER, USER_LDASTER_SIZE),
        "ldso" => (USER_LDSO, USER_LDSO_SIZE),
        "libm.so" => (USER_LIBM, USER_LIBM_SIZE),
        "sotest2" => (USER_SOTEST2, USER_SOTEST2_SIZE),
        "sotest3" => (USER_SOTEST3, USER_SOTEST3_SIZE),
        "sotest4" => (USER_SOTEST4, USER_SOTEST4_SIZE),
        "lt" => (USER_LT, USER_LT_SIZE),
        "klt" => (USER_KLT, USER_KLT_SIZE),
        "ash" => (USER_ASH, USER_ASH_SIZE),
        "appdemo" => (USER_APPDEMO, USER_APPDEMO_SIZE),
        "helloapp" => (USER_HELLOAPP, USER_HELLOAPP_SIZE),
        "aterm" => (USER_ATERM, USER_ATERM_SIZE),
        "aedit" => (USER_AEDIT, USER_AEDIT_SIZE),
        "afiles" => (USER_AFILES, USER_AFILES_SIZE),
        _ => return None,
    };
    if pair.1 == 0 {
        None
    } else {
        Some(pair.0)
    }
}

pub fn exec_current(frame: *mut u64, name: &str) -> Result<(), &'static str> {
    exec_current_args(frame, name, "")
}

/// exec + 参数：参数串写到新空间的 DATA+0x200，x0/x1 交给 start.S 存 __ast_args
pub fn exec_current_args(frame: *mut u64, name: &str, args: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("路径为空");
    }
    let buf = unsafe { &mut *PBUF.0.get() };
    let n = match crate::afs::read_file(name, buf) {
        Ok(n) if n > 0 => n,
        _ => {
            let emb = embed_lookup(name).ok_or("文件不存在，内嵌表里也没有")?;
            buf[..emb.len()].copy_from_slice(emb);
            emb.len()
        }
    };
    let bytes = asp_slice(&buf[..n])?;
    let is_elf = bytes.len() >= 4
        && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0x464C_457F;
    let mut sp = mmu::new_space().ok_or("页帧分配器耗尽")?;
    let entry = if is_elf {
        mmu::load_elf(&mut sp, bytes)?
    } else {
        mmu::load_image(&sp, bytes)?;
        mmu::user_va::CODE
    };
    let old = crate::sched::swap_space_for_exec(sp).ok_or("任务表异常")?;
    crate::mmu::drop_space(&old);
    crate::mmu::activate(&sp);
    crate::sched::reset_ctx_for_exec(frame, entry);
    crate::sched::set_current_name(display_name(name));
    if !args.is_empty() {
        let argva = mmu::user_va::DATA + 0x1F000; // 数据段高位：避开 libc 的 .bss 与用户栈
        if !mmu::ensure_writable(&mut sp, argva, (args.len() + 1) as u64) {
            return Err("参数写不进数据页");
        }
        unsafe {
            let p = argva as *mut u8;
            for (i, b) in args.as_bytes().iter().enumerate() {
                p.add(i).write(*b);
            }
            p.add(args.len()).write(0);
        }
        crate::sched::set_exec_args(frame, argva, args.len() as u64);
        crate::exceptions::note_exec_args(argva, args.len() as u64);
        crate::println!("[EXEC] 参数 {} 字节 @ {:#x}", args.len(), argva);
    }
    crate::println!(
        "[EXEC] 任务 {} → {}（{} 字节，entry {:#x}）",
        crate::sched::current_id(),
        name,
        n,
        entry
    );
    Ok(())
}

/// P4-9：把盘上/内嵌的同名 ELF 当命令跑起来，参数串写到新栈顶下方
/// .asp 应用包 → 内部 ELF：32 字节头 (ASPA | ver1 | off32 | len32 | title16)
fn asp_slice(buf: &[u8]) -> Result<&[u8], &'static str> {
    if buf.len() >= 32 && &buf[0..4] == b"ASPA" {
        let off = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize;
        let len = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
        if off < 32 || len == 0 || off + len > buf.len() {
            return Err("应用包损坏（ASPA 头越界）");
        }
        let tl = buf[16..32].iter().position(|&c| c == 0).unwrap_or(16);
        let title = core::str::from_utf8(&buf[16..16 + tl]).unwrap_or("app");
        crate::println!("[APP] 应用包「{}」里的 ELF {} 字节", title, len);
        return Ok(&buf[off..off + len]);
    }
    Ok(buf)
}

pub fn run_named(name: &str, args: &str) -> Result<u64, &'static str> {
    let buf = unsafe { &mut *PBUF.0.get() };
    // 装载缓冲 256 KiB：比它大的包直接说清楚，别静默截断成"头越界"
    if let Some(f) = crate::afs::raw_inode(name) {
        if f.size as usize > buf.len() {
            return Err("应用包超过 256 KiB 装载上限");
        }
    }
    let n = match crate::afs::read_file(name, buf) {
        Ok(n) if n > 0 && n <= buf.len() => n,
        _ => {
            let emb = embed_lookup(name).ok_or("找不到这个命令")?;
            let m = emb.len().min(buf.len());
            buf[..m].copy_from_slice(&emb[..m]);
            m
        }
    };
    let bytes = asp_slice(&buf[..n])?;
    let is_elf = bytes.len() >= 4
        && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0x464C_457F;
    let mut sp = mmu::new_space().ok_or("页帧分配器耗尽")?;
    let entry = if is_elf {
        mmu::load_elf(&mut sp, bytes)?
    } else {
        mmu::load_image(&sp, bytes)?;
        mmu::user_va::CODE
    };
    // 先把 TTBR0 切到新空间，再按用户虚拟地址写参数（否则断的是旧任务页表）
    crate::mmu::activate(&sp);
    // 参数串放在数据段空闲页（栈页做 argv 在这版内核的 user_ptr_ok 检查里不稳）
    let argva = mmu::user_va::DATA + 0x1F000;
    if !args.is_empty() {
        if !mmu::ensure_writable(&mut sp, argva, (args.len() + 1) as u64) {
            return Err("参数写不进栈页");
        }
        unsafe {
            let p = argva as *mut u8;
            for (i, b) in args.as_bytes().iter().enumerate() {
                p.add(i).write(*b);
            }
            p.add(args.len()).write(0);
        }
    }
    crate::println!("[EXEC] {}{}{}（entry {:#x}）", name, if args.is_empty() { "" } else { " " }, args, entry);
    let id = sched::spawn(sp).ok_or("任务表已满")?;
    sched::set_name(id, display_name(name));
    timer::arm();
    let a = if args.is_empty() { 0 } else { argva };
    Ok(go_user_args(entry, a, args.len() as u64))
}

/// P4-6：把 .so 装进当前任务的空闲库槽并打重定位（RELATIVE / GLOB_DAT / JUMP_SLOT）
/// 返回 handle（1 = 槽 0，2 = 槽 1）；同一任务最多同时驻留两个库。
/// P4-6 收口：把 .so 原文摊到用户地址空间的镜像缓冲，返回字节数。
/// 内核只做"搬字节"这一件事，解析和重定位交给 EL0 的 ld-aster.so。
pub fn so_stage(path: &str) -> Result<usize, &'static str> {
    let sp = sched::current_space().ok_or("当前任务没有地址空间")?;
    let buf = so_buf(0);
    let n = match crate::afs::read_file(path, buf) {
        Ok(n) if n > 0 && n <= buf.len() => n,
        _ => {
            let emb = embed_lookup(path).ok_or("盘上和内嵌表里都没有这个 .so")?;
            let m = emb.len().min(buf.len());
            buf[..m].copy_from_slice(&emb[..m]);
            m
        }
    };
    let lim = crate::mmu::user_va::LOAD_BUF_SIZE as usize;
    if n > lim {
        return Err("库太大，超过 16 KiB 镜像缓冲");
    }
    if !crate::mmu::map_load_buf(sp) {
        return Err("镜像缓冲页帧不够");
    }
    let base = crate::mmu::user_va::LOAD_BUF;
    let mut done = 0usize;
    while done < n {
        let va = base + ((done as u64) & !0xFFFu64);
        let pa = crate::mmu::va_to_pa(sp, va).ok_or("镜像缓冲没映射")?;
        let off = done & 0xFFF;
        let chunk = (0x1000 - off).min(n - done);
        unsafe {
            core::ptr::copy_nonoverlapping(
                buf.as_ptr().add(done),
                (pa as *mut u8).add(off),
                chunk,
            );
            core::arch::asm!("dc cvau, {}", in(reg) pa);
        }
        done += chunk;
    }
    unsafe { core::arch::asm!("dsb ish", "isb") };
    crate::println!("[LD] stage {} → {} 字节 @ {:#x}", path, n, base);
    Ok(n)
}

/// 把已经 stage 的镜像映射进槽 slot（不重定位），返回槽的代码基址。
pub fn lib_map(slot: usize) -> Result<u64, &'static str> {
    if slot >= SO_SLOTS {
        return Err("库槽号越界");
    }
    let sp = sched::current_space().ok_or("当前任务没有地址空间")?;
    if SO_USED[slot].load(Ordering::SeqCst) {
        crate::mmu::unmap_lib_slot(sp, slot);
        crate::dynlink::el_clear_slot(slot as u8);
        SO_USED[slot].store(false, Ordering::SeqCst);
    }
    let buf = so_buf(0);
    let n = SO_LEN[0].load(Ordering::SeqCst);
    if n == 0 {
        return Err("还没 stage 任何镜像");
    }
    let bytes = &buf[..n];
    let so = crate::dynlink::load_so_ex(sp, bytes, slot, true)?;
    SO_LEN[slot].store(n, Ordering::SeqCst);
    SO_USED[slot].store(true, Ordering::SeqCst);
    let (text, _) = crate::mmu::user_va::lib_slot(slot);
    crate::println!(
        "[LD] map 槽 {}：{} 页 代码 {:#x} 数据 {:#x} 平移 {:#x}（内核未做重定位）",
        slot, so.pages, so.text_end, so.data_end, so.delta
    );
    Ok(text)
}

/// EL0 链接器卸载：还页 + 清该槽 EL0 导出
pub fn lib_unmap(slot: usize) -> u32 {
    let sp = match sched::current_space() {
        Some(s) => s,
        None => return 0,
    };
    if slot >= SO_SLOTS {
        return 0;
    }
    let n = crate::mmu::unmap_lib_slot(sp, slot);
    crate::dynlink::el_clear_slot(slot as u8);
    SO_USED[slot].store(false, Ordering::SeqCst);
    SO_LEN[slot].store(0, Ordering::SeqCst);
    crate::println!("[LD] unmap 槽 {} → 还 {} 页", slot, n);
    n
}

pub fn dlopen(path: &str) -> Result<i32, &'static str> {
    let sp = sched::current_space().ok_or("当前任务没有地址空间")?;
    let slot = (0..SO_SLOTS)
        .find(|&i| !SO_USED[i].load(Ordering::SeqCst))
        .ok_or("四个库槽都满了（同一任务最多同时装 4 个 .so）")?;
    let buf = so_buf(slot);
    let r = crate::afs::read_file(path, buf);
    let n = match r {
        Ok(n) if n > 0 && n <= buf.len() => n,
        other => {
            match other {
                Ok(n) => crate::println!("[SO] 读 {} 得 {} 字节（超缓冲），回退内嵌", path, n),
                Err(ref e) => crate::println!("[SO] 读 {} 失败（{}），回退内嵌", path, e),
                _ => crate::println!("[SO] 读 {} 返回空，回退内嵌", path),
            }
            let emb = embed_lookup(path).ok_or("盘上和内嵌表里都没有这个 .so")?;
            let m = emb.len().min(buf.len());
            buf[..m].copy_from_slice(&emb[..m]);
            m
        }
    };
    crate::dynlink::drop_slot_exports(slot as u8);
    let bytes = &buf[..n];
    let so = crate::dynlink::load_so(sp, bytes, slot)?;
    let st = crate::dynlink::relocate(sp, bytes, &[], so.delta)?;
    let ex = crate::dynlink::register_exports(bytes, so.delta, slot as u8);
    SO_LEN[slot].store(n, Ordering::SeqCst);
    SO_USED[slot].store(true, Ordering::SeqCst);
    crate::println!(
        "[SO] 装载 {} → 槽 {}：{} 页  代码 {:#x} 数据 {:#x} 平移 {:#x}；RELATIVE {} / GLOB_DAT {} / JUMP_SLOT {} / 跳过 {}；导出 {} 个",
        path,
        slot,
        so.pages,
        so.text_end,
        so.data_end,
        so.delta,
        st.rel_relative,
        st.rel_glob,
        st.rel_jump,
        st.skipped,
        ex
    );
    Ok(slot as i32 + 1)
}

/// P4-6：在指定库里按名字取导出符号地址（等价 dlsym）
pub fn dlsym(handle: i32, name: &str) -> i64 {
    if !(1..=(SO_SLOTS as i32)).contains(&handle) || name.is_empty() {
        return -1;
    }
    let slot = (handle - 1) as usize;
    if !SO_USED[slot].load(Ordering::SeqCst) {
        return -1;
    }
    if let Some(v) = crate::dynlink::find_in_slot(slot as u8, name) {
        return v as i64;
    }
    let n = SO_LEN[slot].load(Ordering::SeqCst);
    if n == 0 {
        return -1;
    }
    let buf = so_buf(slot);
    match crate::dynlink::lookup(&buf[..n], name) {
        Some(v) => v as i64,
        None => -1,
    }
}

/// P4-6：dlclose —— 把某个槽的库卸掉，页还回页帧池，槽重新可用。
/// 返回还掉的页数；handle 无效返回 Err。
pub fn dlclose(handle: i32) -> Result<u32, &'static str> {
    if !(1..=(SO_SLOTS as i32)).contains(&handle) {
        return Err("handle 不合法（1..4）");
    }
    let slot = (handle - 1) as usize;
    if !SO_USED[slot].load(Ordering::SeqCst) {
        return Err("这个槽本来就没装库");
    }
    let sp = sched::current_space().ok_or("当前任务没有地址空间")?;
    let freed = mmu::unmap_lib_slot(sp, slot);
    crate::dynlink::drop_slot_exports(slot as u8);
    SO_USED[slot].store(false, Ordering::SeqCst);
    SO_LEN[slot].store(0, Ordering::SeqCst);
    crate::println!("[SO] dlclose(handle {}) → 槽 {} 释放 {} 页", handle, slot, freed);
    Ok(freed)
}

/// 线程验证：clone 共享页表、独立栈、每任务 TPIDR_EL0，join 拿退出码
pub fn run_thrd() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("thrd", USER_THRD, USER_THRD_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[THRD] clone：共享页表 + 独立栈 + TPIDR_EL0；主线程 join 两个线程");
    timer::arm();
    mmu::activate(&sa);
    Ok(go_user(mmu::user_va::CODE))
}

/// COW 验证：fork 后父子共享栈页，父写触发复制，子的视图保持 fork 时的旧值
pub fn run_cow() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("cow", USER_COW, USER_COW_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[COW] fork 共享页；父写栈 → 只复制一页，子仍见旧值");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// exec 验证：当前任务从 execd 换成 hello
pub fn run_exec() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("execd", USER_EXECD, USER_EXECD_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[EXEC] execd 先打印一行，然后 execve(\"hello\") 原地换程序");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

/// wait 验证：子睡 5 ms 后 exit(7)，父 wait 拿到 7
pub fn run_wait() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("waitz", USER_WAITZ, USER_WAITZ_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[WAIT] 子进程 sleep 5ms 后 exit(7)，父进程 wait 等僵尸");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

pub fn run_sleep() -> Result<u64, &'static str> {
    sched::reset();
    let sa = { let (b, n) = pick("slp", USER_SLP, USER_SLP_SIZE); make_space(b, n)? };
    let sb = { let (b, n) = pick("slp", USER_SLP, USER_SLP_SIZE); make_space(b, n)? };
    if sched::spawn(sa).is_none() || sched::spawn(sb).is_none() {
        return Err("任务表已满");
    }
    crate::println!("[SLP] 两个任务各 sleep 30 ms × 3 轮：睡的那个让出 CPU");
    timer::arm();
    mmu::activate(&sa);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

pub fn run_from(bytes: &[u8]) -> Result<u64, &'static str> {
    if bytes.is_empty() {
        return Err("文件是空的");
    }
    sched::reset();
    let sp = make_space(bytes, bytes.len())?;
    if sched::spawn(sp).is_none() {
        return Err("任务表已满");
    }
    crate::println!(
        "[LOAD] {} 字节装入新地址空间（code {:#x}），切 EL0",
        bytes.len(),
        mmu::user_va::CODE
    );
    timer::arm();
    mmu::activate(&sp);
    let code = go_user(mmu::user_va::CODE);
    Ok(code)
}

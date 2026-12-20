// Aster Kernel — 异常向量表、IRQ 入口、SVC 系统调用、EL0 故障处理
//
// 16 项向量表按 AArch64 规定排布：
//   0-3   Current EL with SP_EL0      （兜底，内核不用 SP_EL0）
//   4-7   Current EL with SP_ELx      （内核态崩了 → 打印现场停机）
//   8-11  Lower EL using AArch64      （8 = 同步、9 = IRQ，其余兜底）
//   12-15 Lower EL using AArch32      （兜底）
//
// 上下文统一用 272 字节的"陷阱帧"（34 个 u64）：
//   [0..30] x0..x30 | [31] SP_EL0 | [32] ELR_EL1 | [33] SPSR_EL1
// 调度器直接在这个帧上做保存/替换，所以 IRQ 抢占和 SVC 不需要各写一套保存逻辑。
//
// 已知限制：帧里不含 Q0-Q31 / FPCR / FPSR。当前的用户程序都是纯整数代码，
// 一旦有任务用浮点或 NEON，被抢占后寄存器组会串。要做 FP 支持，得在
// SAVE_FRAME/LOAD_FRAME 里加 512 字节 + 2 个系统寄存器（见 roadmap）。
#![allow(dead_code)]

use crate::{gic, mmu, println, sched, timer};
use core::arch::{asm, global_asm};

// ---------------- 异常计数与中断屏蔽 ----------------
//
// 单核体系里"异常同步"主要做三件事：
//   1. 关键区关中断（页表改写、任务表变更不能被 tick 打断）
//   2. 统计各类异常的发生次数，出问题先看计数而不是翻全量串口
//   3. 区分"能修好的缺页/COW"与"真故障"，后者只杀任务不杀内核
static mut EXC_SVC: u32 = 0;
static mut EXC_IRQ: u32 = 0;
static mut EXC_FAULT_FIX: u32 = 0;
static mut EXC_FAULT_KILL: u32 = 0;
static mut EXC_CRASH: u32 = 0;
static mut IN_HANDLER: u32 = 0;

pub fn count_svc() {
    unsafe { EXC_SVC = EXC_SVC.saturating_add(1) };
}
pub fn count_irq() {
    unsafe { EXC_IRQ = EXC_IRQ.saturating_add(1) };
}
pub fn count_fault_fix() {
    unsafe { EXC_FAULT_FIX = EXC_FAULT_FIX.saturating_add(1) };
}
pub fn count_fault_kill() {
    unsafe { EXC_FAULT_KILL = EXC_FAULT_KILL.saturating_add(1) };
}
pub fn count_crash() {
    unsafe { EXC_CRASH = EXC_CRASH.saturating_add(1) };
}

/// (SVC, IRQ, 补页成功, 故障杀任务, 内核崩溃)
pub fn exc_stats() -> (u32, u32, u32, u32, u32) {
    unsafe { (EXC_SVC, EXC_IRQ, EXC_FAULT_FIX, EXC_FAULT_KILL, EXC_CRASH) }
}

/// 保存并关闭 IRQ，返回旧的 DAIF（IRQ 位在 bit 7；I=bit7 是 IRQ mask）
#[inline]
pub fn irq_save() -> u64 {
    let flags: u64;
    unsafe {
        asm!("mrs {}, daif", out(reg) flags, options(nomem, nostack));
        asm!("msr daifset, #2", options(nomem, nostack));
    }
    flags
}

#[inline]
pub fn irq_restore(flags: u64) {
    unsafe {
        asm!("msr daif, {}", in(reg) flags, options(nomem, nostack));
    }
}

/// 进入 EL0 前的内核上下文（全部任务结束后用来 ret 回 shell）
///   [0] 内核 SP | [1..12] x19..x30 | [13] 最后的退出码
#[no_mangle]
pub static mut ASTER_USER_CTX: [u64; 14] = [0; 14];
/// 首次进 EL0 时要塞进 x0/x1 的参数串指针与长度（ctx 已被 callee-saved 占满）
#[used]
#[no_mangle]
pub static mut ASTER_USER_ARGS: u64 = 0;
#[used]
#[no_mangle]
pub static mut ASTER_USER_ARGS_LEN: u64 = 0;

/// exec 返回 EL0 前要放进 x0/x1 的参数串指针（0 = 没有参数）
pub static mut EXEC_ARGVA: core::cell::Cell<u64> = core::cell::Cell::new(0);
static mut EXEC_ARGLEN: u64 = 0;

/// exec 成功后由 task::exec_current_args 调用：统一返回值赋值之后再把 x0/x1 还原成参数
static mut EXEC_ARGSTR: [u8; 64] = [0; 64];
static mut EXEC_ARGSNL: usize = 0;

pub fn note_exec_args(argva: u64, len: u64) {
    unsafe {
        EXEC_ARGVA.set(argva);
        EXEC_ARGLEN = len;
        let n = (len as usize).min(63);
        for i in 0..n {
            EXEC_ARGSTR[i] = core::ptr::read_volatile((argva as *const u8).add(i));
        }
        EXEC_ARGSNL = n;
    }
}

global_asm!(
    r#"
    .section .text
    .align 11
    .global vector_table
vector_table:
    .rept 4
    .align 7
    b aster_unexpected
    .endr

    .rept 4
    .align 7
    b aster_unexpected
    .endr

    .align 7
    b aster_lower_sync
    .align 7
    b aster_lower_irq
    .align 7
    b aster_unexpected
    .align 7
    b aster_unexpected

    .rept 4
    .align 7
    b aster_unexpected
    .endr

    /* ---------- 陷阱帧 800 字节：通用 272 + FP 528 ---------- */
    .macro SAVE_FRAME
    sub     sp, sp, #800
    stp     x0, x1,   [sp, #0]
    stp     x2, x3,   [sp, #16]
    stp     x4, x5,   [sp, #32]
    stp     x6, x7,   [sp, #48]
    stp     x8, x9,   [sp, #64]
    stp     x10, x11, [sp, #80]
    stp     x12, x13, [sp, #96]
    stp     x14, x15, [sp, #112]
    stp     x16, x17, [sp, #128]
    stp     x18, x19, [sp, #144]
    stp     x20, x21, [sp, #160]
    stp     x22, x23, [sp, #176]
    stp     x24, x25, [sp, #192]
    stp     x26, x27, [sp, #208]
    stp     x28, x29, [sp, #224]
    str     x30,      [sp, #240]
    mrs     x0, sp_el0
    str     x0,       [sp, #248]
    mrs     x0, elr_el1
    str     x0,       [sp, #256]
    mrs     x0, spsr_el1
    str     x0,       [sp, #264]
    /* FP：q0..q31 = 512 字节（偏移 272..784），再 fpsr/fpcr。
       基址先挪到 sp+272，因为 stp q 的立即数上限只有 ±512 字节。 */
    add     x0, sp, #272
    stp     q0,  q1,  [x0, #0]
    stp     q2,  q3,  [x0, #32]
    stp     q4,  q5,  [x0, #64]
    stp     q6,  q7,  [x0, #96]
    stp     q8,  q9,  [x0, #128]
    stp     q10, q11, [x0, #160]
    stp     q12, q13, [x0, #192]
    stp     q14, q15, [x0, #224]
    stp     q16, q17, [x0, #256]
    stp     q18, q19, [x0, #288]
    stp     q20, q21, [x0, #320]
    stp     q22, q23, [x0, #352]
    stp     q24, q25, [x0, #384]
    stp     q26, q27, [x0, #416]
    stp     q28, q29, [x0, #448]
    stp     q30, q31, [x0, #480]
    mrs     x0, fpsr
    str     x0,       [sp, #784]
    mrs     x0, fpcr
    str     x0,       [sp, #792]
    .endm

    /* 先装 ELR/SPSR/SP_EL0（借 x1 当临时），再恢复 FP，最后通用寄存器 */
    .macro LOAD_FRAME
    /* 调度器若换了任务，会把新任务的内核栈帧地址放进 NEXT_SP */
    adrp    x1, NEXT_SP
    ldr     x1, [x1, :lo12:NEXT_SP]
    cbz     x1, 9f
    mov     sp, x1
    adrp    x1, NEXT_SP
    str     xzr, [x1, :lo12:NEXT_SP]
9:
    ldr     x1, [sp, #248]
    msr     sp_el0, x1
    ldr     x1, [sp, #256]
    msr     elr_el1, x1
    ldr     x1, [sp, #264]
    msr     spsr_el1, x1
    add     x1, sp, #272
    ldp     q0,  q1,  [x1, #0]
    ldp     q2,  q3,  [x1, #32]
    ldp     q4,  q5,  [x1, #64]
    ldp     q6,  q7,  [x1, #96]
    ldp     q8,  q9,  [x1, #128]
    ldp     q10, q11, [x1, #160]
    ldp     q12, q13, [x1, #192]
    ldp     q14, q15, [x1, #224]
    ldp     q16, q17, [x1, #256]
    ldp     q18, q19, [x1, #288]
    ldp     q20, q21, [x1, #320]
    ldp     q22, q23, [x1, #352]
    ldp     q24, q25, [x1, #384]
    ldp     q26, q27, [x1, #416]
    ldp     q28, q29, [x1, #448]
    ldp     q30, q31, [x1, #480]
    ldr     x1, [sp, #784]
    msr     fpsr, x1
    ldr     x1, [sp, #792]
    msr     fpcr, x1
    ldp     x0, x1,   [sp, #0]
    ldp     x2, x3,   [sp, #16]
    ldp     x4, x5,   [sp, #32]
    ldp     x6, x7,   [sp, #48]
    ldp     x8, x9,   [sp, #64]
    ldp     x10, x11, [sp, #80]
    ldp     x12, x13, [sp, #96]
    ldp     x14, x15, [sp, #112]
    ldp     x16, x17, [sp, #128]
    ldp     x18, x19, [sp, #144]
    ldp     x20, x21, [sp, #160]
    ldp     x22, x23, [sp, #176]
    ldp     x24, x25, [sp, #192]
    ldp     x26, x27, [sp, #208]
    ldp     x28, x29, [sp, #224]
    ldr     x30,      [sp, #240]
    add     sp, sp, #800
    eret
    .endm

    /* ---------- 内核态异常：打印现场停机 ---------- */
aster_unexpected:
    mrs     x3, esr_el1
    mrs     x4, elr_el1
    mrs     x5, far_el1
    mov     x0, x3
    mov     x1, x4
    mov     x2, x5
    bl      exception_report
0:  wfe
    b       0b

    /* ---------- EL0 同步异常：SVC / 用户态故障 ---------- */
aster_lower_sync:
    SAVE_FRAME
    mrs     x0, esr_el1
    mov     x1, sp
    bl      svc_handler
    cmp     x0, #0
    b.eq    1f
    add     sp, sp, #800
    b       aster_task_end
1:  LOAD_FRAME

    /* ---------- EL0 IRQ：定时器抢占 ---------- */
aster_lower_irq:
    SAVE_FRAME
    mov     x0, sp
    bl      irq_handler
    LOAD_FRAME

    /* ---------- 所有任务结束：回内核 shell ---------- */
aster_task_end:
    adrp    x0, ASTER_USER_CTX
    add     x0, x0, :lo12:ASTER_USER_CTX
    ldr     x1, [x0, #0]
    mov     sp, x1
    ldp     x19, x20, [x0, #8]
    ldp     x21, x22, [x0, #24]
    ldp     x23, x24, [x0, #40]
    ldp     x25, x26, [x0, #56]
    ldp     x27, x28, [x0, #72]
    ldp     x29, x30, [x0, #88]
    ldr     x0, [x0, #104]
    ret

    /* ---------- 进入第一个任务并带参数：x0=入口 x1=栈顶 x2=内核栈 x3=参数串 x4=长度 ---------- */
    .global aster_enter_user_args
aster_enter_user_args:
    msr     daifset, #0xf
    adrp    x5, ASTER_USER_ARGS
    add     x5, x5, :lo12:ASTER_USER_ARGS
    str     x3, [x5]
    str     x4, [x5, #8]
    mov     x3, x2
    adrp    x2, ASTER_USER_CTX
    add     x2, x2, :lo12:ASTER_USER_CTX
    str     x3, [x2, #0]
    stp     x19, x20, [x2, #8]
    stp     x21, x22, [x2, #24]
    stp     x23, x24, [x2, #40]
    stp     x25, x26, [x2, #56]
    stp     x27, x28, [x2, #72]
    stp     x29, x30, [x2, #88]
    msr     sp_el0, x1
    msr     elr_el1, x0
    msr     spsr_el1, xzr
    isb
    .irp r, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    mov     x\r, xzr
    .endr
    adrp    x9, ASTER_USER_ARGS
    add     x9, x9, :lo12:ASTER_USER_ARGS
    ldr     x0, [x9]
    ldr     x1, [x9, #8]
    eret

    /* ---------- 进入第一个任务：x0 = 入口，x1 = 用户栈顶 ---------- */
    .global aster_enter_user
aster_enter_user:
    /* x2 = 调用方的内核主栈：存进 ASTER_USER_CTX[0]，任务全部结束后用它 ret 回 shell。
       x3 只当暂存（后面 .irp 会清零）。这里刻意不动 SP_EL1 —— 第一次进 EL0
       先用主栈，等第一次调度 tick 由 load_into + LOAD_FRAME 把帧搬进任务自己的内核栈。 */
    /* 进 EL0 前把中断关掉：这段还在 EL1，定时器 IRQ 若打进来会走
       "Current EL" 的兜底向量（那里只会打印内核异常停机）。eret 会按
       SPSR（=0，DAIF 全开）恢复，所以到 EL0 中断照样开。 */
    msr     daifset, #0xf
    mov     x3, x2
    adrp    x2, ASTER_USER_CTX
    add     x2, x2, :lo12:ASTER_USER_CTX
    adrp    x5, ASTER_USER_ARGS
    add     x5, x5, :lo12:ASTER_USER_ARGS
    str     xzr, [x5]
    str     xzr, [x5, #8]
    str     x3, [x2, #0]
    stp     x19, x20, [x2, #8]
    stp     x21, x22, [x2, #24]
    stp     x23, x24, [x2, #40]
    stp     x25, x26, [x2, #56]
    stp     x27, x28, [x2, #72]
    stp     x29, x30, [x2, #88]

    msr     sp_el0, x1
    msr     elr_el1, x0
    msr     spsr_el1, xzr
    isb

    /* 进 EL0 前清空通用寄存器，不把内核残留值带出去 */
    .irp r, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    mov     x\r, xzr
    .endr
    adrp    x9, ASTER_USER_CTX
    add     x9, x9, :lo12:ASTER_USER_CTX
    ldr     x0, [x9, #104]
    ldr     x1, [x9, #112]
    eret
    "#
);

extern "C" {
    static vector_table: u8;
    fn aster_enter_user(entry: u64, user_sp: u64, kernel_sp: u64) -> u64;
    fn aster_enter_user_args(
        entry: u64,
        user_sp: u64,
        kernel_sp: u64,
        args: u64,
        len: u64,
    ) -> u64;
}

pub fn init() {
    unsafe {
        let addr = &vector_table as *const u8 as u64;
        asm!("msr vbar_el1, {}", in(reg) addr);
        asm!("isb");
    }
}

#[no_mangle]
pub extern "C" fn exception_report(esr: u64, elr: u64, far: u64) -> ! {
    count_crash();
    println!();
    println!("!!! ASTER 内核异常 !!!");
    println!("  ESR_EL1 = {:#018x}", esr);
    println!("  ELR_EL1 = {:#018x}", elr);
    println!("  FAR_EL1 = {:#018x}", far);
    let ec = (esr >> 26) & 0x3F;
    println!("  EC      = {:#04x} ({})", ec, ec_name(ec));
    let sp: u64;
    let spsr: u64;
    unsafe {
        asm!("mov {}, sp", out(reg) sp);
        asm!("mrs {}, spsr_el1", out(reg) spsr);
    }
    crate::crash::show(
        "KERNEL EXCEPTION",
        "内核已停机，关机后重新开机",
        ec_name(ec),
        &[("ELR", elr), ("ESR", esr), ("FAR", far), ("EC", ec), ("SP", sp), ("SPSR", spsr)],
    )
}

/// 定时器中断：清掉本次、装下一次，然后让调度器在帧上换人
#[no_mangle]
pub extern "C" fn irq_handler(frame: *mut u64) {
    count_irq();
    let id = gic::ack();
    if id == 1023 {
        return; // spurious，不写 EOIR
    }
    if id == gic::irq_id() {
        timer::disarm();
        timer::arm();
        sched::tick(frame);
    }
    gic::eoi(id);
}

/// 返回 0 = 继续（帧可能已被换成另一个任务）；1 = 没有任务了，回内核
#[no_mangle]
pub extern "C" fn svc_handler(esr: u64, frame: *mut u64) -> u64 {
    count_svc();
    let ec = (esr >> 26) & 0x3F;

    // P4-2：EL0 数据/指令缺页先试"按需补页"。合法增长（数据 VMA / 栈 VMA）
    // 补好页就返回 0，LOAD_FRAME 会重新执行出错的那条指令；真越界才落到下面。
    if ec == 0x24 || ec == 0x20 {
        let far: u64;
        unsafe { asm!("mrs {}, far_el1", out(reg) far) };
        if crate::sched::fault_in_current_space(far) {
            return 0;
        }
    }

    if ec != 0x15 {
        let far: u64;
        unsafe { asm!("mrs {}, far_el1", out(reg) far) };
        let elr = unsafe { core::ptr::read_volatile((frame as *const u64).add(32)) };
        println!();
        println!("!!! 用户态故障（Aster 捕获，内核继续运行）!!!");
        println!("  EC      = {:#04x} ({})", ec, ec_name(ec));
        println!("  ELR     = {:#018x}  (出错指令)", elr);
        println!("  FAR     = {:#018x}  (访问地址)", far);
        println!("  ESR     = {:#018x}", esr);
        println!("  → 任务 {} 被终止", sched::current_id());
        set_return_code(1);
        return kill_current(frame, 1);
    }

    unsafe {
        let f = core::slice::from_raw_parts_mut(frame, sched::FRAME_WORDS);
        let nr = f[8];
        let a0 = f[0];
        let a1 = f[1];
        let a2 = f[2];
        let a3 = f[3];

        // SEC-005：fd 表按任务归属校验，先把调用者身份交给 VFS
        crate::vfs::set_caller(crate::sched::current_id());
        let ret: i64 = match nr {
            // fork：深拷贝地址空间，父返回子 pid，子返回 0
            220 => match crate::sched::fork_current(frame) {
                Some(pid) => {
                    println!("[SVC] fork → 子任务 {}（共享页 + COW，没拷一页）", pid);
                    pid as i64
                }
                None => {
                    println!("[SVC] fork → 失败（页帧不足或任务表满）");
                    -12
                }
            },
            // execve(path)：按名字从盘上（或内嵌）重新装载当前任务
            221 => {
                let mut pb = [0u8; 64];
                if !sched::user_ptr_ok(a0, 1) {
                    println!("[SVC] execve(path={:#x}) → EFAULT", a0);
                    -14
                } else {
                    match user_cstr(a0, &mut pb) {
                        None => -14,
                        Some(0) => -22,
                        Some(len) => {
                            let name = core::str::from_utf8(&pb[..len]).unwrap_or("");
                            let mut ab = [0u8; 64];
                            let argstr = if a1 != 0 {
                                match user_cstr(a1, &mut ab) {
                                    Some(0) | None => "",
                                    Some(al) => core::str::from_utf8(&ab[..al]).unwrap_or(""),
                                }
                            } else {
                                ""
                            };
                            match crate::task::exec_current_args(frame, name, argstr) {
                                Ok(()) => 0,
                                Err(e) => {
                                    println!("[SVC] execve(\"{}\") → {}", name, e);
                                    -8
                                }
                            }
                        }
                    }
                }
            }
            // clone(entry, arg, sp, tls)：造一个同组线程（共享页表，独立栈 + TLS）
            222 => match crate::sched::clone_thread(a0, a1, a2, a3) {
                Ok(tid) => {
                    println!("[SVC] clone → 线程 {}（共享地址空间，sp={:#x} tls={:#x}）", tid, a2, a3);
                    tid as i64
                }
                Err(e) => {
                    println!("[SVC] clone(entry={:#x}, sp={:#x}) → {}", a0, a2, e);
                    e
                }
            },
            // wait(pid)：回收僵尸子进程，返回它的退出码
            260 => match crate::sched::wait_child(frame, a0 as i64) {
                crate::sched::Wait::Done(code) => {
                    println!("[SVC] wait({}) → 子退出码 {}", a0 as i64, code);
                    code
                }
                crate::sched::Wait::Blocked => 0,
            },
            // Aster 自定义（1000 起，避开 Linux 编号）：sleep(ms)
            1060 => {
                // dlopen：把盘上的 .so 装进库区并打重定位
                let mut pb = [0u8; 64];
                let host: &str = if a0 == 0 {
                    "libdemo.so"
                } else {
                    match user_cstr(a0, &mut pb) {
                        Some(0) | None => return (-22i64) as u64,
                        Some(len) => core::str::from_utf8(&pb[..len]).unwrap_or(""),
                    }
                };
                match crate::task::dlopen(host) {
                    Ok(h) => h as i64,
                    Err(e) => {
                        println!("[SO] dlopen({}) 失败：{}", host, e);
                        -2
                    }
                }
            }
            1061 => {
                // dlsym：handle + 符号名 → 绝对地址
                let mut pb = [0u8; 64];
                let name: &str = match user_cstr(a1, &mut pb) {
                    Some(0) | None => return (-22i64) as u64,
                    Some(len) => core::str::from_utf8(&pb[..len]).unwrap_or(""),
                };
                let v = crate::task::dlsym(a0 as i32, name);
                println!("[SO] dlsym({}) → {:#x}", name, v);
                v
            }
            1062 => {
                // dlclose：handle → 卸掉那个库槽
                match crate::task::dlclose(a0 as i32) {
                    Ok(n) => n as i64,
                    Err(e) => {
                        println!("[SO] dlclose({}) 失败：{}", a0 as i32, e);
                        -2i64
                    }
                }
            }
            113 => {
                // clock_gettime(clockid, ts*)：写 {tv_sec, tv_nsec}
                // 秒来自 PL031（+8 小时），亚秒来自开机以来的单调计数
                if !sched::user_ptr_writable(a1, 16) {
                    println!("[SVC] clock_gettime(ts={:#x}) → EFAULT", a1);
                    -14i64
                } else {
                    let now = crate::timer::monotonic_ns();
                    let mut sec = (now / 1_000_000_000) as u64;
                    let nsec = now % 1_000_000_000;
                    if let Some(u) = crate::rtc::read_utc() {
                        sec = u + crate::rtc::offset_hours() as u64 * 3600;
                    }
                    let p = a1 as *mut u8;
                    unsafe {
                        core::ptr::write_unaligned(p as *mut u64, sec);
                        core::ptr::write_unaligned(p.add(8) as *mut u64, nsec);
                    }
                    sec as i64
                }
            }
            278 => {
                // getrandom(buf, len, flags)：CNTPCT 抖动 + xorshift
                if a1 == 0 || !sched::user_ptr_writable(a0, a1) {
                    -14i64
                } else {
                    let n = a1 as usize;
                    let p = a0 as *mut u8;
                    let mut i = 0usize;
                    while i < n {
                        let mut v = crate::timer::entropy();
                        let k = (n - i).min(8);
                        for j in 0..k {
                            unsafe {
                                core::ptr::write_unaligned(p.add(i + j), (v & 0xff) as u8);
                            }
                            v >>= 8;
                        }
                        i += k;
                    }
                    n as i64
                }
            }
            129 => {
                // kill(pid, sig)：致命信号 = 128+sig 退出，留给父 wait 回收
                let r = crate::sched::kill(a0 as i64, a1 as i32);
                println!("[SIG] kill(pid={}, sig={}) → {}", a0 as i64, a1 as i32, r);
                r
            }
            1063 => {
                // EL0 链接器第 1 步：把 .so 原文摊到镜像缓冲（0x44452000）
                let mut pb = [0u8; 64];
                let host: &str = match user_cstr(a0, &mut pb) {
                    Some(0) | None => return (-22i64) as u64,
                    Some(len) => core::str::from_utf8(&pb[..len]).unwrap_or(""),
                };
                match crate::task::so_stage(host) {
                    Ok(n) => n as i64,
                    Err(e) => {
                        println!("[LD] stage({}) 失败：{}", host, e);
                        -2i64
                    }
                }
            }
            1064 => {
                // EL0 链接器第 2 步：按已 stage 的镜像映射槽（不做重定位）
                match crate::task::lib_map(a0 as usize) {
                    Ok(base) => base as i64,
                    Err(e) => {
                        println!("[LD] lib_map({}) 失败：{}", a0, e);
                        -2i64
                    }
                }
            }
            1065 => {
                // EL0 链接器第 3 步：注册一条导出（slot, name, addr）
                let mut pb = [0u8; 64];
                let name = match user_cstr(a1, &mut pb) {
                    Some(0) | None => return (-22i64) as u64,
                    Some(len) => &pb[..len],
                };
                if crate::dynlink::el_add(a0 as u8, name, a2) {
                    1i64
                } else {
                    0i64
                }
            }
            1066 => {
                // EL0 链接器查外部符号：先 EL0 表，再内核已装库
                let mut pb = [0u8; 64];
                let name = match user_cstr(a0, &mut pb) {
                    Some(0) | None => return (-22i64) as u64,
                    Some(len) => &pb[..len],
                };
                let v = crate::dynlink::resolve(name).unwrap_or(0);
                println!("[LD] find({}) → {:#x}", core::str::from_utf8(name).unwrap_or("?"), v);
                v as i64
            }
            1068 => {
                // EL0 链接器最后一步：槽里代码页收回 RO+X（写完 .got.plt 就该关窗）
                let sp = match crate::sched::current_space() {
                    Some(s) => s,
                    None => return (-22i64) as u64,
                };
                let n = crate::mmu::protect_lib_slot(sp, a0 as usize);
                println!("[LD] protect 槽 {} → {} 页收回 RO+X", a0, n);
                n as i64
            }
            1067 => {
                // EL0 链接器卸载：还页 + 清该槽的 EL0 导出
                crate::task::lib_unmap(a0 as usize) as i64
            }
            1070 => {
                // 应用框架：开窗（title, w, h）
                let mut pb = [0u8; 64];
                let title = match user_cstr(a0, &mut pb) {
                    Some(0) | None => "",
                    Some(l) => core::str::from_utf8(&pb[..l]).unwrap_or("app"),
                };
                crate::appwin::create(title, a1 as u32, a2 as u32)
            }
            1071 => crate::appwin::map(),
            1072 => {
                crate::appwin::present();
                1i64
            }
            1073 => {
                // 取事件：{kind, a, b} 三个 i32 写到用户指针
                if a0 == 0 || !sched::user_ptr_writable(a0, 12) {
                    -14i64
                } else {
                    crate::appwin::pump();
                    let mut ev = [0i32; 3];
                    let r = crate::appwin::poll(&mut ev);

                    if r == 1 {
                        unsafe {
                            let p = a0 as *mut i32;
                            core::ptr::write_unaligned(p, ev[0]);
                            core::ptr::write_unaligned(p.add(1), ev[1]);
                            core::ptr::write_unaligned(p.add(2), ev[2]);
                        }
                    }
                    r
                }
            }
            1075 => {
                // 应用框架：登记一行文字（x, y, *s，字符串以 \0 结尾）
                if !sched::user_ptr_ok(a2, 1) {
                    -14i64
                } else {
                    let mut pb = [0u8; 64];
                    match user_cstr(a2, &mut pb) {
                        None => -14,
                        Some(0) => -22,
                        Some(len) => {
                            let s = core::str::from_utf8(&pb[..len]).unwrap_or("");
                            crate::appwin::text(a0 as i32, a1 as i32, s, 0);
                            len as i64
                        }
                    }
                }
            }
            1090 => {
                // 取 exec 带来的参数串：1090(buf, cap) → 长度
                if a0 == 0 || a1 <= 0 || !sched::user_ptr_writable(a0, a1 as u64) {
                    -14i64
                } else {
                    unsafe {
                        let n = EXEC_ARGSNL.min(a1 as usize - 1);
                        let p = a0 as *mut u8;
                        for i in 0..n { core::ptr::write_volatile(p.add(i), EXEC_ARGSTR[i]); }
                        core::ptr::write_volatile(p.add(n), 0);
                        n as i64
                    }
                }
            }
            1077 => {
                // 带颜色的文本：1077(x, y, *s, rgb) —— 语法高亮/主题色靠它
                if !sched::user_ptr_ok(a2, 1) {
                    -14i64
                } else {
                    let mut pb = [0u8; 64];
                    match user_cstr(a2, &mut pb) {
                        None => -14,
                        Some(0) => -22,
                        Some(len) => {
                            let s = core::str::from_utf8(&pb[..len]).unwrap_or("");
                            crate::appwin::text(a0 as i32, a1 as i32, s, (a3 as u32) & 0x00ff_ffff);
                            len as i64
                        }
                    }
                }
            }
            1076 => {
                crate::appwin::text_clear();
                1i64
            }
            1074 => {
                crate::appwin::close();
                1i64
            }
            1000 => {
                let blocked = crate::sched::block_current(frame, a0);
                if blocked || a0 >= 100 {
                    println!(
                        "[SVC] sleep({} ms) → {}",
                        a0,
                        if blocked { "让出 CPU" } else { "原地等到期" }
                    );
                }
                0
            }
            56 => {
                let mut pb = [0u8; 64];
                if !sched::user_ptr_ok(a1, 1) {
                    println!("[SVC] openat(path={:#x}) → EFAULT", a1);
                    -14
                } else {
                    match user_cstr(a1, &mut pb) {
                        None => -14,
                        Some(0) => -22,
                        Some(len) => {
                            let path = core::str::from_utf8(&pb[..len]).unwrap_or("");
                            let wr = (a2 & 0o1) != 0 || (a2 & 0x40) != 0;
                            match crate::vfs::open(path, wr) {
                                Ok(fd) => {
                                    println!("[SVC] openat(\"{}\") → fd {}", path, fd);
                                    fd as i64
                                }
                                Err(e) => {
                                    println!("[SVC] openat(\"{}\") → {}", path, e);
                                    e
                                }
                            }
                        }
                    }
                }
            }
            57 => {
                let r = crate::vfs::close(a0 as i32);
                if r < 0 {
                    println!("[SVC] close({}) → {}", a0, r);
                } else {
                    println!("[SVC] close({}) → 已释放", a0);
                }
                r
            }
            61 => {
                // readdir（getdents64 的简版布局：每项 32 字节 ino/typ/namelen/name[24]）
                if !sched::user_ptr_writable(a1, a2) {
                    println!("[SVC] readdir(buf={:#x}) → EFAULT", a1);
                    -14
                } else {
                    let out = core::slice::from_raw_parts_mut(a1 as *mut u8, a2 as usize);
                    let r = crate::vfs::readdir(a0 as i32, out);
                    println!("[SVC] readdir(fd={}, {}) → {} 字节", a0, a2, r);
                    r
                }
            }
            62 => {
                let r = crate::vfs::lseek(a0 as i32, a1 as i64, a2 as u32);
                println!(
                    "[SVC] lseek(fd={}, off={}, whence={}) → {}",
                    a0,
                    a1 as i64,
                    a2,
                    r
                );
                r
            }
            80 => {
                // fstat：64 字节，8 个 u64（size/ino/mode/typ/uid/gid/mtime/首块）
                if !sched::user_ptr_writable(a1, 64) {
                    println!("[SVC] fstat(wbuf={:#x}) → EFAULT", a1);
                    -14
                } else {
                    match crate::vfs::meta_of(a0 as i32) {
                        Ok((size, ino, mode, typ, uid, gid, mtime, blk)) => {
                            let p = a1 as *mut u8;
                            let vals = [
                                size as u64,
                                ino as u64,
                                mode as u64,
                                typ as u64,
                                uid as u64,
                                gid as u64,
                                mtime as u64,
                                blk as u64,
                            ];
                            for (i, v) in vals.iter().enumerate() {
                                unsafe {
                                    core::ptr::write_unaligned(
                                        p.add(i * 8) as *mut u64,
                                        *v,
                                    );
                                }
                            }
                            println!(
                                "[SVC] fstat(fd={}) → size={} ino={} mode={:o} type={}",
                                a0, size, ino, mode, typ
                            );
                            0
                        }
                        Err(e) => {
                            println!("[SVC] fstat(fd={}) → {}", a0, e);
                            e
                        }
                    }
                }
            }
            63 => {
                // fd=0 且自己是前台任务：从键盘字符环读（轮询式，没字符返 0）
                if a0 == 0 && crate::tty::fg() != 0 && crate::tty::fg() == sched::current_id() {
                    if !sched::user_ptr_writable(a1, a2) {
                        println!("[SVC] read(tty, buf={:#x}) → EFAULT", a1);
                        -14i64
                    } else {
                        let out = unsafe {
                            core::slice::from_raw_parts_mut(a1 as *mut u8, a2 as usize)
                        };
                        crate::tty::read(out) as i64
                    }
                } else if a0 == 0 {
                    0
                } else if !sched::user_ptr_writable(a1, a2) {
                    println!("[SVC] read(fd={}, buf={:#x}) → EFAULT", a0, a1);
                    -14
                } else {
                    let out = core::slice::from_raw_parts_mut(a1 as *mut u8, a2 as usize);
                    let r = crate::vfs::read(a0 as i32, out);
                    println!("[SVC] read(fd={}, {}) → {} 字节", a0, a2, r);
                    r
                }
            }
            64 => {
                let fd = a0;
                if fd >= 3 {
                    if !sched::user_ptr_ok(a1, a2) {
                        -14
                    } else {
                        let s = core::slice::from_raw_parts(a1 as *const u8, a2 as usize);
                        crate::vfs::write(fd as i32, s)
                    }
                } else if fd != 1 && fd != 2 {
                    println!("[SVC] write(fd={}) → EBADF", fd);
                    -9
                } else if !sched::user_ptr_ok(a1, a2) && !sched::user_ptr_writable(a1, a2) {
                    println!(
                        "[SVC] write(fd={}, buf={:#x}, len={}) → EFAULT（指针不可用：越界或尚未映射）",
                        fd, a1, a2
                    );
                    -14
                } else {
                    let s = core::slice::from_raw_parts(a1 as *const u8, a2 as usize);
                    // 用户程序写 stdout：串口一份、桌面终端窗口一份。
                    // 只走 putc 的话，界面上跑 `load` 会"什么都没打印"，其实全到串口去了。
                    for &b in s {
                        crate::uart::putc(b);
                    }
                    if let Ok(t) = core::str::from_utf8(s) {
                        crate::term::write(t);
                    }
                    // 用户程序在前台跑时内核 shell 多半阻塞着，没人调 ui::tick，
                    // 这里写完就主动刷一帧，桌面上才看得见输出。
                    if crate::fb::available() {
                        crate::ui::redraw();
                    }
                    a2 as i64
                }
            }
            93 => {
                println!("[SVC] exit({})  ← 任务 {}", a0 as i64, sched::current_id());
                set_return_code(a0);
                return kill_current(frame, a0 as i64);
            }
            124 => {
                // sched_yield：主动让出，帧可能已经被换成别的任务
                sched::yield_current(frame);
                0
            }
            172 => sched::current_id() as i64,
            _ => {
                println!("[SVC] 未知系统调用号 {} → ENOSYS", nr);
                -38
            }
        };
        f[0] = ret as u64;
        unsafe {
            if EXEC_ARGVA.get() != 0 {
                f[0] = EXEC_ARGVA.get();
                f[1] = EXEC_ARGLEN;
                EXEC_ARGVA.set(0);
            }
        }
    }
    0
}

/// 杀掉当前任务：还有别的任务就把帧换成下一个（返回 0），全没了返回 1
fn kill_current(frame: *mut u64, code: i64) -> u64 {
    if sched::exit_current(frame, code) {
        0
    } else {
        timer::disarm();
        1
    }
}

fn set_return_code(code: u64) {
    unsafe {
        ASTER_USER_CTX[13] = code;
    }
}

/// 切回内核页表（任务全部退出、或从用户态被异常赶回来时用）
pub fn activate_kernel_space() {
    crate::mmu::activate_kernel();
}

/// 进 EL0。kernel_sp 是"任务结束后要回到的内核栈"—— 调用前已经把 SP_EL1
/// 切到任务自己的内核栈，所以这里必须由调用方先把主栈指针读出来传进来。
pub fn enter_user_state_args(entry: u64, user_sp: u64, kernel_sp: u64, args: u64, len: u64) -> u64 {
    unsafe { aster_enter_user_args(entry, user_sp, kernel_sp, args, len) }
}

pub fn enter_user_state(entry: u64, user_sp: u64, kernel_sp: u64) -> u64 {
    unsafe { aster_enter_user(entry, user_sp, kernel_sp) }
}

fn ec_name(ec: u64) -> &'static str {
    match ec {
        0x00 => "未知原因",
        0x0E => "非法指令",
        0x15 => "SVC 系统调用",
        0x18 => "MSR/MRS 访问陷阱",
        0x20 => "指令中止",
        0x21 => "数据中止(同 EL)",
        0x24 => "数据中止(低 EL)",
        0x3C => "断点",
        _ => "其他",
    }
}

/// 从用户地址读一个以 0 结尾的字符串，逐字节校验页权限（最多 64 字节）
unsafe fn user_cstr(ptr: u64, out: &mut [u8; 64]) -> Option<usize> {
    let mut i = 0usize;
    while i < 64 {
        if !sched::user_ptr_ok(ptr + i as u64, 1) {
            return None;
        }
        let b = core::ptr::read_volatile((ptr + i as u64) as *const u8);
        if b == 0 {
            return Some(i);
        }
        out[i] = b;
        i += 1;
    }
    Some(64)
}

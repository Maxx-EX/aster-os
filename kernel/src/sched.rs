// Aster Kernel — 任务表、优先级调度、阻塞/唤醒、fork/exec/wait
//
// 上下文用统一的"陷阱帧"表示（800 字节 = 100 个 u64）：
//   [0..30]  x0..x30
//   [31]     SP_EL0
//   [32]     ELR_EL1
//   [33]     SPSR_EL1
//   [34..97] q0..q31（FP 区，见 exceptions.rs 的 SAVE_FRAME）
//   [98]     FPSR
//   [99]     FPCR
//
// 调度策略（P4-3 收尾）：
//   · 优先级数值越小越优先（1 最高，16 默认）；同优先级轮转
//   · 每任务时间片 4 个 tick（timer 周期 2 ms）；片内不切，片尽必切
//   · 老化：Ready 但一直没轮到的任务每 10 个 tick 提一档，避免饿死
//   · Blocked 不参与；到期由 tick 里的 wake_due 拉回 Ready
//   · Zombie 不参与，等父进程 wait 回收
//
// 地址空间：每任务一张 TTBR0；fork 共享物理页（COW），exec 换整张空间。
#![allow(static_mut_refs)]

use core::arch::asm;

pub const FRAME_WORDS: usize = 100;
pub const IX_SP_EL0: usize = 31;
pub const IX_ELR: usize = 32;
pub const IX_SPSR: usize = 33;

/// 默认优先级与时间片（tick 数）
const PRIO_DEFAULT: u8 = 16;
const PRIO_MIN: u8 = 1;
const SLICE_TICKS: u16 = 4;
const AGING_TICKS: u16 = 10;

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Ready,
    /// 阻塞（sleep / 等子进程）：不参与轮转；sleep 到期或子退出时唤醒
    Blocked,
    /// 已退出但还没被父 wait 回收的僵尸
    Zombie,
    Dead,
}

#[derive(Clone, Copy)]
pub struct Task {
    pub ctx: [u64; FRAME_WORDS],
    pub state: State,
    pub id: u32,
    pub switches: u32,
    /// 该任务自己的地址空间（L1/L2/L3 + 用户页），切任务时换 TTBR0
    pub space: crate::mmu::Space,
    /// 该任务自己的内核栈顶（2 页，SP_EL1 切过去；陷阱帧压在这上面）
    pub kstack_top: u64,
    /// Blocked 状态的唤醒时刻（ms）；u64::MAX 表示"等事件"（如 wait）
    pub wake_at: u64,
    /// 调度优先级（1 最高）
    pub prio: u8,
    /// 本时间片还剩几个 tick
    pub slice: u16,
    /// 连续等待（被老化用）
    pub wait_ticks: u16,
    /// 父任务号（0 = 无父，退出直接 Dead）
    pub parent: u32,
    /// 退出码（Zombie 时给父 wait 读）
    pub exit_code: i64,
    /// 线程组 id（= leader 的 id）；0 = 自己是 leader（独立进程）
    pub tgid: u32,
    /// 是否线程：true 时不拥有地址空间，借用 tgid 那个任务的
    pub thread: bool,
    /// TLS 基址（TPIDR_EL0），切换任务时写回
    pub tls: u64,
    /// 本任务累计占用 CPU 的定时器 tick 数（每个 tick 2 ms）
    pub cpu_ticks: u64,
    /// 任务名（桌面任务管理器显示）
    pub name: [u8; 16],
}

pub const MAX_TASKS: usize = 8;

impl Task {
    const EMPTY: Task = Task {
        ctx: [0; FRAME_WORDS],
        state: State::Dead,
        id: 0,
        switches: 0,
        space: crate::mmu::Space::EMPTY,
        kstack_top: 0,
        wake_at: 0,
        prio: PRIO_DEFAULT,
        slice: SLICE_TICKS,
        wait_ticks: 0,
        parent: 0,
        exit_code: 0,
        tgid: 0,
        thread: false,
        tls: 0,
        cpu_ticks: 0,
        name: [0; 16],
    };
}

/// 调度器要求"下一次 LOAD_FRAME 用的 SP"。Rust 里绝不直接 msr sp_el1 ——
/// 函数返回序列要从 sp 恢复 callee-saved，切早了会读垃圾。由汇编的
/// LOAD_FRAME 头两行消费掉（见 exceptions.rs）。
#[no_mangle]
pub static mut NEXT_SP: u64 = 0;

/// 线程不拥有地址空间：它借用 tgid 对应的 leader 任务的空间。
/// 返回 leader 在任务表里的下标（找不到就返回自己，让调用方自然失败）。
unsafe fn leader_idx(i: usize) -> usize {
    if !TASKS[i].thread {
        return i;
    }
    let g = TASKS[i].tgid;
    for k in 0..NTASKS {
        if TASKS[k].id == g && !TASKS[k].thread {
            return k;
        }
    }
    i
}

unsafe fn space_of(i: usize) -> *mut crate::mmu::Space {
    &mut TASKS[leader_idx(i)].space as *mut crate::mmu::Space
}

static mut TASKS: [Task; MAX_TASKS] = [Task::EMPTY; MAX_TASKS];
static mut NTASKS: usize = 0;
static mut CURRENT: usize = 0;
static mut TOTAL_SWITCHES: u32 = 0;
static mut PREEMPTIONS: u32 = 0;
static mut IRQ_TICKS: u32 = 0;
static mut FORKS: u32 = 0;
static mut EXITS: u32 = 0;
static mut WAITS: u32 = 0;
static mut ZOMBIES: u32 = 0;
static mut EXECS: u32 = 0;
static mut THREADS: u32 = 0;
static mut JOINS: u32 = 0;

/// 登记一个任务（无父）：给它一个地址空间，返回任务号
pub fn spawn(space: crate::mmu::Space) -> Option<u32> {
    // 新进程空间里一个库都没有 —— 库表必须清空。
    // （不能靠"页表地址变了"判断：新空间常复用刚释放的同一批页帧。）
    crate::task::libs_reset();
    spawn_child(space, 0)
}

/// 登记一个子任务：parent 是父任务号（fork 用）
pub fn spawn_child(space: crate::mmu::Space, parent: u32) -> Option<u32> {
    if !space.valid() {
        return None;
    }
    unsafe {
        if NTASKS >= MAX_TASKS {
            return None;
        }
        // 每任务一张 8 KiB 内核栈：SVC / 缺页 / 抢占的陷阱帧各压各的，
        // 两个任务同时陷进内核也不会互相踩。
        let kstack = match crate::frame::alloc_pages(2) {
            Some(b) => b,
            None => {
                crate::mmu::drop_space(&space);
                return None;
            }
        };
        let i = NTASKS;
        let id = (i + 1) as u32;
        let mut t = Task::EMPTY;
        t.state = State::Ready;
        t.id = id;
        t.space = space;
        t.kstack_top = kstack + 0x2000;
        t.parent = parent;
        if parent != 0 {
            for k in 0..NTASKS {
                if TASKS[k].id == parent {
                    t.name = TASKS[k].name;
                    break;
                }
            }
        } else {
            let raw = b"user";
            t.name[..raw.len()].copy_from_slice(raw);
        }
        // 所有任务的 VA 布局一致，只是背后的物理页各自独立
        t.ctx[IX_SP_EL0] = crate::mmu::user_va::STACK_TOP;
        t.ctx[IX_ELR] = crate::mmu::user_va::CODE;
        t.ctx[IX_SPSR] = 0; // EL0t、DAIF 全开
        TASKS[i] = t;
        NTASKS += 1;
        // 新起的进程（不是 fork 出来的子）接管键盘：read(fd=0) 归它
        if parent == 0 {
            crate::tty::set_fg(id);
        }
        // 从 shell 直接起的任务：上一个任务槽已经 EMPTY/Dead（exit 后空间被
        // drop），此时 CURRENT 还指着那张空空间 —— 用户态第一个 SVC（比如
        // printf 的 write）会用 user_ptr_ok 查它，必 EFAULT。这里把 CURRENT
        // 指到新任务；fork 时父空间仍有效，不受影响。
        if CURRENT >= i || !TASKS[CURRENT].space.valid() {
            CURRENT = i;
        }
        Some(id)
    }
}

/// 重新开始一批任务（shell 里第二次 run 之前调用）。
/// 释放地址空间、内核栈；僵尸槽一并清掉。
pub fn reset() {
    unsafe {
        for i in 0..NTASKS {
            if !TASKS[i].thread && TASKS[i].space.valid() {
                crate::mmu::drop_space(&TASKS[i].space);
            }
            if TASKS[i].kstack_top != 0 {
                crate::frame::free(TASKS[i].kstack_top - 0x2000);
                crate::frame::free(TASKS[i].kstack_top - 0x1000);
            }
        }
        NTASKS = 0;
        CURRENT = 0;
        TOTAL_SWITCHES = 0;
        PREEMPTIONS = 0;
        IRQ_TICKS = 0;
        FORKS = 0;
        EXITS = 0;
        WAITS = 0;
        ZOMBIES = 0;
        EXECS = 0;
        THREADS = 0;
        JOINS = 0;
        for t in TASKS.iter_mut() {
            *t = Task::EMPTY;
        }
    }
}

pub fn switches_total() -> u32 {
    unsafe { TOTAL_SWITCHES }
}

pub fn count() -> usize {
    unsafe { NTASKS }
}

pub fn current_id() -> u32 {
    unsafe {
        if CURRENT < NTASKS {
            TASKS[CURRENT].id
        } else {
            0
        }
    }
}

#[derive(Clone, Copy)]
pub struct TaskInfo {
    pub id: u32,
    pub parent: u32,
    pub tgid: u32,
    pub state: u8,
    pub prio: u8,
    pub switches: u32,
    pub cpu_ticks: u64,
    pub mem_kb: u32,
    pub thread: bool,
    pub name: [u8; 16],
}

impl TaskInfo {
    const EMPTY: TaskInfo = TaskInfo {
        id: 0,
        parent: 0,
        tgid: 0,
        state: 0,
        prio: 0,
        switches: 0,
        cpu_ticks: 0,
        mem_kb: 0,
        thread: false,
        name: [0; 16],
    };
}

fn copy_task_name(dst: &mut [u8; 16], name: &str) {
    let bytes = name.as_bytes();
    let n = bytes.len().min(15);
    dst[..n].copy_from_slice(&bytes[..n]);
    dst[n..].fill(0);
}

pub fn set_name(id: u32, name: &str) {
    unsafe {
        for i in 0..NTASKS {
            if TASKS[i].id == id {
                copy_task_name(&mut TASKS[i].name, name);
                break;
            }
        }
    }
}

pub fn set_current_name(name: &str) {
    unsafe {
        if CURRENT < NTASKS {
            copy_task_name(&mut TASKS[CURRENT].name, name);
        }
    }
}

pub fn list() -> ([TaskInfo; MAX_TASKS], usize) {
    let mut out = [TaskInfo::EMPTY; MAX_TASKS];
    unsafe {
        for i in 0..NTASKS {
            let t = &TASKS[i];
            let mem_kb = if t.thread {
                0
            } else {
                (crate::mmu::resident_pages(&t.space) as u32).saturating_mul(4)
            };
            out[i] = TaskInfo {
                id: t.id,
                parent: t.parent,
                tgid: t.tgid,
                state: t.state as u8,
                prio: t.prio,
                switches: t.switches,
                cpu_ticks: t.cpu_ticks,
                mem_kb,
                thread: t.thread,
                name: t.name,
            };
        }
        (out, NTASKS)
    }
}

pub fn state_name(code: u8) -> &'static str {
    match code {
        0 => "就绪",
        1 => "等待",
        2 => "退出",
        _ => "结束",
    }
}

/// [ptr, ptr+len) 在**当前**地址空间里是否每页都已映射。
pub fn range_mapped(ptr: u64, len: u64) -> bool {
    unsafe {
        if CURRENT >= NTASKS || !TASKS[CURRENT].space.valid() {
            return false;
        }
        if len == 0 {
            return true;
        }
        let sp = &TASKS[leader_idx(CURRENT)].space;
        let last = ptr.saturating_add(len - 1) & !0xFFF;
        let mut va = ptr & !0xFFF;
        loop {
            if !crate::mmu::mapped(sp, va) {
                return false;
            }
            if va >= last {
                return true;
            }
            va = va.saturating_add(0x1000);
        }
    }
}

/// 系统调用读用户缓冲：VMA 范围 + 实映射
/// 当前任务的地址空间（给 dlopen 这类要改页表的系统调用用）
pub fn current_space() -> Option<&'static mut crate::mmu::Space> {
    unsafe {
        if CURRENT >= NTASKS {
            return None;
        }
        let sp = &mut *space_of(CURRENT);
        if sp.valid() {
            Some(sp)
        } else {
            None
        }
    }
}

pub fn user_ptr_ok(ptr: u64, len: u64) -> bool {
    unsafe {
        if CURRENT >= NTASKS {
            return false;
        }
        crate::mmu::va_ok_read(&TASKS[leader_idx(CURRENT)].space, ptr, len)
    }
}

/// 系统调用写用户缓冲：在可写 VMA 内，并顺手拆 COW / 补零页
pub fn user_ptr_writable(ptr: u64, len: u64) -> bool {
    unsafe {
        if CURRENT >= NTASKS {
            return false;
        }
        crate::mmu::ensure_writable(&mut *space_of(CURRENT), ptr, len)
    }
}

/// 当前任务缺页 / COW：把 FAR 交给 mmu，成功返回 true（重新执行指令）
pub fn fault_in_current_space(far: u64) -> bool {
    unsafe {
        if CURRENT < NTASKS && TASKS[leader_idx(CURRENT)].space.valid() {
            let ok = crate::mmu::fault(&mut *space_of(CURRENT), far);
            if ok {
                crate::exceptions::count_fault_fix();
            } else {
                crate::exceptions::count_fault_kill();
            }
            ok
        } else {
            false
        }
    }
}

/// 把到期（wake_at <= now）的 Blocked 任务改回 Ready。每次 tick 先做一次。
unsafe fn wake_due(now: u64) {
    for i in 0..NTASKS {
        if TASKS[i].state == State::Blocked && TASKS[i].wake_at != u64::MAX && TASKS[i].wake_at <= now {
            TASKS[i].state = State::Ready;
            TASKS[i].wait_ticks = 0;
        }
    }
}

/// 老化：Ready 但连续 10 个 tick 没被选中的，优先级提一档
unsafe fn age_ready() {
    for i in 0..NTASKS {
        if i != CURRENT && TASKS[i].state == State::Ready {
            TASKS[i].wait_ticks = TASKS[i].wait_ticks.saturating_add(1);
            if TASKS[i].wait_ticks >= AGING_TICKS {
                TASKS[i].wait_ticks = 0;
                if TASKS[i].prio > PRIO_MIN {
                    TASKS[i].prio -= 1;
                }
            }
        }
    }
}

/// 选下一个 Ready：优先级数值最小者；同 prio 从 CURRENT+1 轮转取第一个
unsafe fn pick_next() -> Option<usize> {
    if NTASKS == 0 {
        return None;
    }
    let mut best: Option<usize> = None;
    for k in 1..=NTASKS {
        let i = (CURRENT + k) % NTASKS;
        if TASKS[i].state != State::Ready {
            continue;
        }
        best = match best {
            None => Some(i),
            Some(b) => {
                if TASKS[i].prio < TASKS[b].prio {
                    Some(i)
                } else {
                    Some(b)
                }
            }
        };
    }
    best
}

unsafe fn load_into(_frame: &mut [u64], idx: usize) {
    // 先换地址空间：下一行返回用户态的指令就只能看到新任务的页。
    // 同组线程共用 leader 的那一张 TTBR0 —— 这正是"线程"的定义。
    let li = leader_idx(idx);
    crate::mmu::activate(&TASKS[li].space);
    // TLS：TPIDR_EL0 是每任务状态，必须跟着任务切换写
    asm!("msr tpidr_el0, {}", in(reg) TASKS[idx].tls);
    // 再把陷阱帧搬到**该任务自己的内核栈**顶端，并把 SP_EL1 切过去。
    // 返回路径上的 LOAD_FRAME 从 sp 读帧，所以这里必须 sp = top - 800。
    let top = TASKS[idx].kstack_top;
    let dst = (top - 800) as *mut u64;
    core::ptr::copy_nonoverlapping(TASKS[idx].ctx.as_ptr(), dst, FRAME_WORDS);
    NEXT_SP = top - 800;
    asm!("dsb sy");
    TASKS[idx].switches = TASKS[idx].switches.saturating_add(1);
    CURRENT = idx;
    TOTAL_SWITCHES = TOTAL_SWITCHES.saturating_add(1);
}

/// 当前任务阻塞 ms 毫秒。返回 true = 帧已换给别人；false = 没有别的任务可跑，
/// 已经原地等到了 deadline，帧还是自己的（继续执行）。
pub fn block_current(frame: *mut u64, ms: u64) -> bool {
    unsafe {
        if CURRENT >= NTASKS {
            return false;
        }
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        TASKS[CURRENT].ctx.copy_from_slice(&f);
        let wake = crate::timer::now_ms().saturating_add(ms);
        TASKS[CURRENT].wake_at = wake;
        TASKS[CURRENT].state = State::Blocked;
        match pick_next() {
            Some(n) => {
                load_into(&mut f, n);
                true
            }
            None => {
                // 只剩自己：不回内核、也不 wfi（异常入口把 IRQ 关了，wfi 会睡死），
                // 原地自旋等到 deadline，再把自己标回 Ready。
                while crate::timer::now_ms() < wake {
                    core::hint::spin_loop();
                }
                TASKS[CURRENT].state = State::Ready;
                false
            }
        }
    }
}

/// 定时器中断里调用：保存当前任务、按优先级/时间片决定是否换人
pub fn tick(frame: *mut u64) {
    unsafe {
        IRQ_TICKS = IRQ_TICKS.saturating_add(1);
        if CURRENT >= NTASKS {
            return;
        }
        let now = crate::timer::now_ms();
        wake_due(now);
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);

        let cur_ready = TASKS[CURRENT].state == State::Ready;
        if cur_ready {
            TASKS[CURRENT].ctx.copy_from_slice(&f);
            TASKS[CURRENT].slice = TASKS[CURRENT].slice.saturating_sub(1);
            TASKS[CURRENT].cpu_ticks = TASKS[CURRENT].cpu_ticks.saturating_add(1);
        }
        age_ready();

        // 当前任务时间片还没用完时，即使别的任务 Ready 也不能在 tick 里抢 CPU。
        // 否则 sched_yield 刚切过去，下一次定时器中断就可能把它切回原任务，
        // 主动让出的严格交替会被破坏。
        let keep_current = cur_ready && TASKS[CURRENT].slice > 0;
        if keep_current {
            TASKS[CURRENT].ctx.copy_from_slice(&f);
        } else if let Some(n) = pick_next() {
            TASKS[n].slice = SLICE_TICKS;
            TASKS[n].wait_ticks = 0;
            if cur_ready {
                PREEMPTIONS = PREEMPTIONS.saturating_add(1);
            }
            load_into(&mut f, n);
        } else if cur_ready {
            TASKS[CURRENT].slice = SLICE_TICKS;
            TASKS[CURRENT].ctx.copy_from_slice(&f);
        }
    }
}

/// fork：共享物理页 + COW（见 mmu::clone_space）。子任务拿到与父相同的
/// 陷阱帧，ELR 就是 fork 返回点，只把 x0 清 0；父返回子任务号。
pub fn fork_current(frame: *mut u64) -> Option<u32> {
    unsafe {
        if CURRENT >= NTASKS {
            return None;
        }
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        TASKS[CURRENT].ctx.copy_from_slice(&f);
        let parent = TASKS[CURRENT].id;
        FORKS = FORKS.saturating_add(1);
        let child_space = crate::mmu::clone_space(&TASKS[leader_idx(CURRENT)].space)?;
        let id = spawn_child(child_space, parent)?;
        let ci = NTASKS - 1;
        TASKS[ci].ctx.copy_from_slice(&f);
        TASKS[ci].ctx[0] = 0; // 子进程里 fork 返回 0
        TASKS[ci].prio = TASKS[CURRENT].prio;
        Some(TASKS[ci].id)
    }
}

/// clone：创建一个线程 —— 共享当前线程组的地址空间（不复制页表），
/// 给独立栈指针与 TLS 基址，从 entry(arg) 开始跑。
/// 返回新线程的 tid（父线程拿它 wait/join）；线程自身从入口开始，不返回到调用点。
pub fn clone_thread(entry: u64, arg: u64, sp: u64, tls: u64) -> Result<u32, i64> {
    unsafe {
        if CURRENT >= NTASKS {
            return Err(-10);
        }
        let li = leader_idx(CURRENT);
        let spc = &TASKS[li].space;
        if !spc.valid() {
            return Err(-22);
        }
        // 入口必须落在可执行 VMA；栈必须落在**任意可写 VMA** 内且 16 字节对齐
        // （栈 VMA 只是主线程的默认区；pthread 的栈从堆里 malloc，属于 data VMA）
        let mut code_ok = false;
        for v in spc.vmas[..spc.nvma].iter() {
            if v.executable() && v.covers(entry) {
                code_ok = true;
            }
        }
        if !code_ok || sp & 0xF != 0 || sp < 0x1000 {
            return Err(-22);
        }
        let mut stack_ok = false;
        for v in spc.vmas[..spc.nvma].iter() {
            if v.writable() && v.covers(sp - 1) {
                stack_ok = true;
            }
        }
        if !stack_ok {
            return Err(-22);
        }
        if NTASKS >= MAX_TASKS {
            return Err(-11);
        }
        let kstack = match crate::frame::alloc_pages(2) {
            Some(b) => b,
            None => return Err(-12),
        };
        let i = NTASKS;
        let id = (i + 1) as u32;
        let mut t = Task::EMPTY;
        t.state = State::Ready;
        t.id = id;
        t.space = crate::mmu::Space::EMPTY; // 借用 leader 的，不拥有
        t.kstack_top = kstack + 0x2000;
        t.parent = TASKS[CURRENT].id; // 谁 clone 的，谁 wait
        t.tgid = TASKS[li].id;
        t.thread = true;
        t.tls = tls;
        t.prio = TASKS[CURRENT].prio;
        // 线程的"陷阱帧"就是它的初始用户态现场：x0=arg，栈/入口/TLS 各自独立
        t.ctx[0] = arg;
        t.ctx[IX_SP_EL0] = sp;
        t.ctx[IX_ELR] = entry;
        t.ctx[IX_SPSR] = 0;
        TASKS[i] = t;
        NTASKS += 1;
        THREADS = THREADS.saturating_add(1);
        Ok(id)
    }
}

/// exec：把当前任务的地址空间换成新的（新的由 task::exec_current 装好），
/// 返回旧空间让调用方回收。当前 TTBR0 由调用方在装载完之后切。
pub fn swap_space_for_exec(new: crate::mmu::Space) -> Option<crate::mmu::Space> {
    unsafe {
        if CURRENT >= NTASKS || !new.valid() {
            return None;
        }
        // 线程 exec 没有意义（会把同组其他线程的地址空间换掉）
        let li = leader_idx(CURRENT);
        if li != CURRENT {
            crate::mmu::drop_space(&new);
            return None;
        }
        let old = TASKS[li].space;
        TASKS[li].space = new;
        EXECS = EXECS.saturating_add(1);
        Some(old)
    }
}

/// 重置当前任务的用户态现场（exec 用）：所有通用寄存器清零、
/// 入口/栈/SPSR 换新，FP 区也清掉（不把上一个程序的浮点残留带进去）。
pub fn reset_ctx_for_exec(frame: *mut u64, entry: u64) {
    unsafe {
        let f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        for x in f.iter_mut() {
            *x = 0;
        }
        f[IX_SP_EL0] = crate::mmu::user_va::STACK_TOP;
        f[IX_ELR] = entry;
        f[IX_SPSR] = 0;
        if CURRENT < NTASKS {
            TASKS[CURRENT].ctx.copy_from_slice(f);
        }
    }
}

/// exec 带参数：x0/x1 放参数串指针与长度（start.S 会存进 __ast_args）
pub fn set_exec_args(frame: *mut u64, ptr: u64, len: u64) {
    unsafe {
        let f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        f[0] = ptr;
        f[1] = len;
        if CURRENT < NTASKS {
            TASKS[CURRENT].ctx[0] = ptr;
            TASKS[CURRENT].ctx[1] = len;
        }
    }
}

/// wait：回收一个僵尸子进程。
///   Done(code) = 立刻拿到了退出码（没有子返回 -10，暂时不行返回 -11）
///   Blocked    = 自己已被阻塞，帧换给了别人，子退出后会唤醒
pub enum Wait {
    Done(i64),
    Blocked,
}

pub fn wait_child(frame: *mut u64, pid: i64) -> Wait {
    unsafe {
        if CURRENT >= NTASKS {
            return Wait::Done(-10);
        }
        let me = TASKS[CURRENT].id;

        // 1) 有现成的僵尸：直接回收
        for i in 0..NTASKS {
            if TASKS[i].state == State::Zombie
                && TASKS[i].parent == me
                && (pid < 0 || TASKS[i].id == pid as u32)
            {
                let code = TASKS[i].exit_code;
                if TASKS[i].thread {
                    JOINS = JOINS.saturating_add(1);
                }
                TASKS[i] = Task::EMPTY;
                WAITS = WAITS.saturating_add(1);
                return Wait::Done(code);
            }
        }

        // 2) 还有活着的子：阻塞等
        let mut live = false;
        for i in 0..NTASKS {
            if TASKS[i].id != me
                && TASKS[i].parent == me
                && matches!(TASKS[i].state, State::Ready | State::Blocked)
            {
                live = true;
            }
        }
        if !live {
            return Wait::Done(-10); // ECHILD
        }

        // 3) 保存现场，把 ELR 退回到 syscall 指令本身 —— 唤醒后重新执行
        //    wait，这次子已经 Zombie，立刻拿到退出码。
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        TASKS[CURRENT].ctx.copy_from_slice(&f);
        let elr = TASKS[CURRENT].ctx[IX_ELR].saturating_sub(4);
        TASKS[CURRENT].ctx[IX_ELR] = elr;
        TASKS[CURRENT].state = State::Blocked;
        TASKS[CURRENT].wake_at = u64::MAX;

        if advance(&mut f) {
            Wait::Blocked
        } else {
            // 子也在等别的事件：不死等，报 EAGAIN 让用户重试
            TASKS[CURRENT].state = State::Ready;
            Wait::Done(-11)
        }
    }
}

/// 没有 Ready 但还有"定时阻塞"的任务时，不能直接放弃回内核：
/// 在 SVC 里 IRQ 是关的，睡着的子进程永远等不到唤醒。这里原地 spin 到
/// 最早的 deadline，把到期的拉回 Ready，再正常切换。
unsafe fn advance(f: &mut [u64]) -> bool {
    if let Some(n) = pick_next() {
        TASKS[n].slice = SLICE_TICKS;
        load_into(f, n);
        return true;
    }
    let mut earliest = u64::MAX;
    for i in 0..NTASKS {
        if TASKS[i].state == State::Blocked && TASKS[i].wake_at != u64::MAX {
            if TASKS[i].wake_at < earliest {
                earliest = TASKS[i].wake_at;
            }
        }
    }
    if earliest == u64::MAX {
        return false;
    }
    while crate::timer::now_ms() < earliest {
        core::hint::spin_loop();
    }
    wake_due(earliest);
    if let Some(n) = pick_next() {
        TASKS[n].slice = SLICE_TICKS;
        load_into(f, n);
        return true;
    }
    false
}

/// 当前任务主动让出 CPU（sched_yield）。帧换人后返回 true。
pub fn yield_current(frame: *mut u64) -> bool {
    unsafe {
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        if CURRENT < NTASKS && TASKS[CURRENT].state == State::Ready {
            TASKS[CURRENT].ctx.copy_from_slice(&f);
        }
        match pick_next() {
            Some(n) => {
                TASKS[n].slice = SLICE_TICKS;
                load_into(&mut f, n);
                true
            }
            None => false,
        }
    }
}

/// 当前任务调用 exit：有父就变僵尸等回收，没有就直接 Dead。
/// 返回 true = 还有任务在跑（帧已换人）；false = 全跑完了，该回内核。
pub fn exit_current(frame: *mut u64, code: i64) -> bool {
    unsafe {
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        if CURRENT < NTASKS {
            let ci = CURRENT;
            TASKS[ci].exit_code = code;
            crate::tty::clear(TASKS[ci].id);
            EXITS = EXITS.saturating_add(1);
            let parent = TASKS[ci].parent;

            // 线程只还自己的内核栈；地址空间属于 leader，不能在这里释放
            if !TASKS[ci].thread && TASKS[ci].space.valid() {
                // leader 退出 = 整个线程组结束：把还活着的同组线程一并收掉，
                // 否则它们会继续用一张已经被 drop 的页表（use-after-free）
                let myid = TASKS[ci].id;
                for k in 0..NTASKS {
                    if k != ci
                        && TASKS[k].thread
                        && TASKS[k].tgid == myid
                        && !matches!(TASKS[k].state, State::Dead)
                    {
                        if TASKS[k].kstack_top != 0 {
                            crate::frame::free(TASKS[k].kstack_top - 0x2000);
                            crate::frame::free(TASKS[k].kstack_top - 0x1000);
                            TASKS[k].kstack_top = 0;
                        }
                        TASKS[k].state = State::Dead;
                    }
                }
                crate::mmu::drop_space(&TASKS[ci].space);
                TASKS[ci].space = crate::mmu::Space::EMPTY;
            }
            if TASKS[ci].kstack_top != 0 {
                crate::frame::free(TASKS[ci].kstack_top - 0x2000);
                crate::frame::free(TASKS[ci].kstack_top - 0x1000);
                TASKS[ci].kstack_top = 0;
            }

            let has_parent = parent != 0
                && (0..NTASKS).any(|i| {
                    TASKS[i].id == parent && !matches!(TASKS[i].state, State::Dead)
                });
            if has_parent {
                TASKS[ci].state = State::Zombie;
                ZOMBIES = ZOMBIES.saturating_add(1);
                // 唤醒正在 wait 的父
                for i in 0..NTASKS {
                    if TASKS[i].id == parent
                        && TASKS[i].state == State::Blocked
                        && TASKS[i].wake_at == u64::MAX
                    {
                        TASKS[i].state = State::Ready;
                        TASKS[i].wake_at = 0;
                        TASKS[i].wait_ticks = 0;
                    }
                }
            } else {
                TASKS[ci].state = State::Dead;
            }
        }
        if advance(&mut f) {
            true
        } else {
            // 所有任务都结束了：切回内核自己的页表再回 shell
            crate::exceptions::activate_kernel_space();
            false
        }
    }
}

/// P4-7：信号的最简处置 —— 只处理"致命"语义（kill）。
/// 目标不是自己就按 128+sig 退出：整组线程收掉、地址空间还池、内核栈还池，
/// 有父则留僵尸等 wait 回收（退出码 = 128+sig，和 Unix 的约定一致）。
pub fn kill(pid: i64, sig: i32) -> i64 {
    unsafe {
        for i in 0..NTASKS {
            if TASKS[i].id != pid as u32 || matches!(TASKS[i].state, State::Dead) {
                continue;
            }
            if i == CURRENT {
                return -3; // ESRCH 的近似：自我终止请走 exit
            }
            let code = 128i64 + sig as i64;
            TASKS[i].exit_code = code;
            crate::tty::clear(TASKS[i].id);
            if !TASKS[i].thread {
                let myid = TASKS[i].id;
                for k in 0..NTASKS {
                    if k != i
                        && TASKS[k].thread
                        && TASKS[k].tgid == myid
                        && !matches!(TASKS[k].state, State::Dead)
                    {
                        if TASKS[k].kstack_top != 0 {
                            crate::frame::free(TASKS[k].kstack_top - 0x2000);
                            crate::frame::free(TASKS[k].kstack_top - 0x1000);
                            TASKS[k].kstack_top = 0;
                        }
                        TASKS[k].state = State::Dead;
                    }
                }
                if TASKS[i].space.valid() {
                    crate::mmu::drop_space(&TASKS[i].space);
                    TASKS[i].space = crate::mmu::Space::EMPTY;
                }
            }
            if TASKS[i].kstack_top != 0 {
                crate::frame::free(TASKS[i].kstack_top - 0x2000);
                crate::frame::free(TASKS[i].kstack_top - 0x1000);
                TASKS[i].kstack_top = 0;
            }
            let parent = TASKS[i].parent;
            let has_parent = parent != 0
                && (0..NTASKS).any(|k| TASKS[k].id == parent && !matches!(TASKS[k].state, State::Dead));
            if has_parent {
                TASKS[i].state = State::Zombie;
                ZOMBIES = ZOMBIES.saturating_add(1);
                for k in 0..NTASKS {
                    if TASKS[k].id == parent
                        && TASKS[k].state == State::Blocked
                        && TASKS[k].wake_at == u64::MAX
                    {
                        TASKS[k].state = State::Ready;
                        TASKS[k].wake_at = 0;
                        TASKS[k].wait_ticks = 0;
                    }
                }
            } else {
                TASKS[i].state = State::Dead;
            }
            return 0;
        }
        -3
    }
}

/// 当前每个任务占的物理页数（调试用）
pub fn space_count() -> usize {
    unsafe {
        let mut n = 0;
        for i in 0..NTASKS {
            if !TASKS[i].thread && TASKS[i].space.valid() {
                n += 1;
            }
        }
        n
    }
}

/// 每任务概况：id/状态/优先级/切换次数/退出码
pub fn dump_tasks() {
    unsafe {
        crate::println!("  任务   状态      优先  时间片  切换  父  退出码  组  TLS");
        for i in 0..NTASKS {
            let t = &TASKS[i];
            let st = match t.state {
                State::Ready => "Ready",
                State::Blocked => "Blocked",
                State::Zombie => "Zombie",
                State::Dead => "Dead",
            };
            crate::println!(
                "  {:>4}   {:<8}  {:>4}  {:>5}  {:>4}  {:>2}  {:>4}  {:>2}  {:#x}",
                t.id,
                st,
                t.prio,
                t.slice,
                t.switches,
                t.parent,
                t.exit_code,
                t.tgid,
                t.tls
            );
        }
    }
}

pub struct Stats {
    pub tasks: usize,
    pub switches: u32,
    pub preemptions: u32,
    pub ticks: u32,
    pub forks: u32,
    pub exits: u32,
    pub waits: u32,
    pub zombies: u32,
    pub execs: u32,
    pub threads: u32,
    pub joins: u32,
    pub shared: usize,
}

pub fn stats() -> Stats {
    unsafe {
        Stats {
            tasks: NTASKS,
            switches: TOTAL_SWITCHES,
            preemptions: PREEMPTIONS,
            ticks: IRQ_TICKS,
            forks: FORKS,
            exits: EXITS,
            waits: WAITS,
            zombies: ZOMBIES,
            execs: EXECS,
            threads: THREADS,
            joins: JOINS,
            shared: crate::frame::shared_pages(),
        }
    }
}

// Aster Kernel — 任务表与轮转调度（阶段二·抢占）
//
// 上下文用统一的"陷阱帧"表示，34 个 u64：
//   [0..30]  x0..x30
//   [31]     SP_EL0
//   [32]     ELR_EL1
//   [33]     SPSR_EL1
//
// 这样 IRQ 抢占时不需要另造一套保存逻辑：把帧存进 Task.ctx，
// 把下一个任务的 ctx 写回同一帧，`eret` 出去就已经是另一个任务了。
//
// 注意：这一版所有任务共用同一张 TTBR0 页表，只是各自占不同的 2 MiB 区
// （A: 0x4440_0000，B: 0x4460_0000）。任务之间互相读得到对方的页 ——
// 真正的地址空间隔离要等每个任务一张页表，见 docs/roadmap.md 阶段二 #4。
#![allow(static_mut_refs)]

use core::arch::asm;

pub const FRAME_WORDS: usize = 100;
pub const IX_SP_EL0: usize = 31;
pub const IX_ELR: usize = 32;
pub const IX_SPSR: usize = 33;

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Ready,
    /// 阻塞（等 sleep / 未来等 I/O）：不参与轮转，到期由 tick 唤醒
    Blocked,
    Dead,
}

#[derive(Clone, Copy)]
pub struct Task {
    pub ctx: [u64; FRAME_WORDS],
    pub state: State,
    pub id: u32,
    pub switches: u32,
    /// 该任务自己的地址空间（L1/L2/L3 + 代码页 + 栈页），切任务时换 TTBR0
    pub space: crate::mmu::Space,
    /// 该任务自己的内核栈顶（2 页，SP_EL1 切过去；陷阱帧压在这上面）
    pub kstack_top: u64,
    /// Blocked 状态的唤醒时刻（ms）；只对 Blocked 有意义
    pub wake_at: u64,
}

const MAX_TASKS: usize = 4;

impl Task {
    const EMPTY: Task = Task {
        ctx: [0; FRAME_WORDS],
        state: State::Dead,
        id: 0,
        switches: 0,
        space: crate::mmu::Space::EMPTY,
        kstack_top: 0,
        wake_at: 0,
    };
}

/// 调度器要求"下一次 LOAD_FRAME 用的 SP"。Rust 里绝不直接 msr sp_el1 ——
/// 函数返回序列要从 sp 恢复 callee-saved，切早了会读垃圾。由汇编的
/// LOAD_FRAME 头两行消费掉（见 exceptions.rs）。
#[no_mangle]
pub static mut NEXT_SP: u64 = 0;

static mut TASKS: [Task; MAX_TASKS] = [Task::EMPTY; MAX_TASKS];
static mut NTASKS: usize = 0;
static mut CURRENT: usize = 0;
static mut TOTAL_SWITCHES: u32 = 0;

/// 登记一个任务：给它一个地址空间，返回任务号（同时作为 getpid 的返回值）
pub fn spawn(space: crate::mmu::Space) -> Option<u32> {
    if !space.valid() {
        return None;
    }
    unsafe {
        if NTASKS >= MAX_TASKS {
            return None;
        }
        // 每任务一张 8 KiB 内核栈：SVC / 缺页 / 抢占的陷阱帧各压各的，
        // 不再共用内核主栈 —— 两个任务同时陷进内核也不会互相踩。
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
        // 所有任务的 VA 布局一致，只是背后的物理页各自独立
        t.ctx[IX_SP_EL0] = crate::mmu::user_va::STACK_TOP;
        t.ctx[IX_ELR] = crate::mmu::user_va::CODE;
        t.ctx[IX_SPSR] = 0; // EL0t、DAIF 全开
        TASKS[i] = t;
        NTASKS += 1;
        Some(id)
    }
}

/// 重新开始一批任务（shell 里第二次 run 之前调用）。
/// 上一批已经全部结束（SP_EL1 早就回到内核主栈），这里把它们的地址空间和
/// 每任务内核栈一起还给页帧池 —— 否则一晚上敲十几次 run 就把池子漏光。
pub fn reset() {
    unsafe {
        for i in 0..NTASKS {
            if TASKS[i].space.valid() {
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

/// [ptr, ptr+len) 在**当前**地址空间里是否每页都已映射。
/// syscall 拿用户指针时除了查 VMA 范围，还得查这个 —— 否则内核读
/// 一个"承诺了但还没补页"的地址，会把自己打进 Data Abort。
pub fn range_mapped(ptr: u64, len: u64) -> bool {
    unsafe {
        if CURRENT >= NTASKS || !TASKS[CURRENT].space.valid() {
            return false;
        }
        if len == 0 {
            return true;
        }
        let sp = &TASKS[CURRENT].space;
        let last = ptr.saturating_add(len - 1) & !0xFFF; // 末字节所在页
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

/// 当前任务缺页：把 FAR 交给 mmu 按需补页，成功返回 true（重新执行指令）
pub fn fault_in_current_space(far: u64) -> bool {
    unsafe {
        if CURRENT < NTASKS && TASKS[CURRENT].space.valid() {
            crate::mmu::fault(&TASKS[CURRENT].space, far)
        } else {
            false
        }
    }
}

/// 把到期（wake_at <= now）的 Blocked 任务改回 Ready。每次 tick 先做一次。
unsafe fn wake_due(now: u64) {
    for i in 0..NTASKS {
        if TASKS[i].state == State::Blocked && TASKS[i].wake_at <= now {
            TASKS[i].state = State::Ready;
        }
    }
}

unsafe fn pick_next() -> Option<usize> {
    if NTASKS == 0 {
        return None;
    }
    for k in 1..=NTASKS {
        let i = (CURRENT + k) % NTASKS;
        if TASKS[i].state == State::Ready {
            return Some(i);
        }
    }
    None
}

unsafe fn load_into(_frame: &mut [u64], idx: usize) {
    // 先换地址空间：下一行返回用户态的指令就只能看到新任务的页
    crate::mmu::activate(&TASKS[idx].space);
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

/// 定时器中断里调用：保存当前任务、切到下一个 Ready 任务
pub fn tick(frame: *mut u64) {
    unsafe {
        wake_due(crate::timer::now_ms());
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);

        if CURRENT < NTASKS && TASKS[CURRENT].state == State::Ready {
            TASKS[CURRENT].ctx.copy_from_slice(&f);
            TASKS[CURRENT].state = State::Ready;
        }

        if let Some(n) = pick_next() {
            load_into(&mut f, n);
        } else {
            // 没有别的任务可跑：保持当前上下文原样（等价于这次 tick 白给）
            if CURRENT < NTASKS {
                TASKS[CURRENT].ctx.copy_from_slice(&f);
            }
        }
    }
}

/// fork 的第一版：深拷贝当前地址空间（含数据/栈已长出来的页），
/// 子任务拿到与父完全相同的陷阱帧（ELR 就是 fork 之后那条指令），
/// 只把 x0 改成 0；父任务返回子任务号。
pub fn fork_current(frame: *mut u64) -> Option<u32> {
    unsafe {
        if CURRENT >= NTASKS {
            return None;
        }
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        TASKS[CURRENT].ctx.copy_from_slice(&f);
        let child_space = crate::mmu::clone_space(&TASKS[CURRENT].space)?;
        let id = spawn(child_space)?;
        let ci = NTASKS - 1;
        TASKS[ci].ctx.copy_from_slice(&f);
        TASKS[ci].ctx[0] = 0; // 子进程里 fork 返回 0
        Some(TASKS[ci].id)
    }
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
                load_into(&mut f, n);
                true
            }
            None => false,
        }
    }
}

/// 当前任务调用 exit：标记 Dead 并把 CPU 交给下一个任务。
/// 返回 true = 还有任务在跑（帧已换人）；false = 全跑完了，该回内核。
pub fn exit_current(frame: *mut u64) -> bool {
    unsafe {
        let mut f = core::slice::from_raw_parts_mut(frame, FRAME_WORDS);
        if CURRENT < NTASKS {
            TASKS[CURRENT].state = State::Dead;
        }
        match pick_next() {
            Some(n) => {
                load_into(&mut f, n);
                true
            }
            None => {
                // 所有任务都结束了：切回内核自己的页表再回 shell
                crate::exceptions::activate_kernel_space();
                false
            }
        }
    }
}

/// 当前每个任务占的物理页数（调试用）
pub fn space_count() -> usize {
    unsafe {
        let mut n = 0;
        for i in 0..NTASKS {
            if TASKS[i].space.valid() {
                n += 1;
            }
        }
        n
    }
}

pub fn stats() -> &'static str {
    struct Buf {
        d: [u8; 96],
        n: usize,
    }
    impl core::fmt::Write for Buf {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &b in s.as_bytes() {
                if self.n < 95 {
                    self.d[self.n] = b;
                    self.n += 1;
                }
            }
            Ok(())
        }
    }
    unsafe {
        static mut B: Buf = Buf { d: [0; 96], n: 0 };
        B.n = 0;
        let _ = core::fmt::write(
            &mut B,
            format_args!("任务数 {}，总切换 {}", NTASKS, TOTAL_SWITCHES),
        );
        B.d[B.n] = 0;
        core::str::from_utf8_unchecked(&B.d[..B.n])
    }
}

// Aster Kernel — MMU：AArch64 4 KiB 粒度，39 位虚拟地址
//
// 阶段二把"粗粒度恒等映射"升级成带权限隔离的三级页表：
//
//   L1[0]        [0, 1 GiB)    Device        AP=EL1RW  UXN=1
//   L1[1]   →    L2 表（覆盖 [1, 2 GiB)，QEMU virt 的 RAM 在这里）
//     L2[i]      每项 2 MiB Normal 块       AP=EL1RW  UXN=1   ← 内核用
//     L2[34] →   L3 表（覆盖 0x4440_0000..0x4460_0000，用户段）
//       L3[0]    code  0x4440_0000          AP=EL0RW  UXN=0   ← EL0 可执行
//       L3[1]    留空 —— 一道 guard 页，越界立刻 fault
//       L3[2]    stack 0x4440_2000          AP=EL0RW  UXN=1   ← EL0 可读写、不可执行
//   L1[2], L1[3] [2, 4 GiB)    Normal        AP=EL1RW  UXN=1
//
// 关键点：内核自己的页 AP=0b00（只有 EL1 能访问），所以 EL0 的代码
// 就算拿着 0x4040_0000 这种地址也读不到内核 —— 这是硬件强制的隔离，
// 不是靠软件检查。
#![allow(dead_code)]

use core::arch::asm;

#[repr(C, align(4096))]
struct PageTable([u64; 512]);

static mut L1_TABLE: PageTable = PageTable([0; 512]);
static mut L2_RAM: PageTable = PageTable([0; 512]);
static mut L2_LOW: PageTable = PageTable([0; 512]);
static mut L3_USER_A: PageTable = PageTable([0; 512]);
static mut L3_USER_B: PageTable = PageTable([0; 512]);
static mut L2_HIGHDEV: PageTable = PageTable([0; 512]);

const ATTR_NORMAL: u64 = 0;
const ATTR_DEVICE: u64 = 1;

// AP[7:6]：0b00 = EL1 读写、EL0 无权限；0b01 = EL0/EL1 都可读写
const AP_EL1_RW: u64 = 0b00;
const AP_ALL_RW: u64 = 0b01;
/// EL1 与 EL0 都只读 —— 用户代码页用它：能读能执行、谁都写不进去。
/// 注意 AP 编码：bit2=1 表示只读，bit1=0 表示 EL0 无访问权，所以 0b10
/// 是"EL1 只读 + EL0 完全不可访问"，不是"EL0 只读"。这里要的是 0b11。
const AP_RO_ALL: u64 = 0b11;

const PA_MASK: u64 = 0x0000_FFFF_FFFF_F000;
const ATTR_MASK: u64 = 0xFFFF_0000_0000_0FFF;
/// 软件位 bit55：这页是"共享的写时复制页"（AP=只读，谁写谁拆）。
/// AArch64 把 4 KiB 页描述符的 bit 55:52 留给实现/软件用，硬件会忽略。
const COW_BIT: u64 = 1 << 55;
const HI_ATTR: u64 = 0xFFFF_0000_0000_0000;

/// 改一个页描述符的 AP 位 / COW 标记，**必须完整保留物理页号（bit47:12）**。
/// 之前写成 `d & ATTR_MASK` 把 PA 抹成 0 —— 页表仍然"有效"，EL0 写去打
/// 0x0 的设备窗口，父子的值互相看不见，表象就是"COW 不隔离"。
#[inline]
fn repack_pte(d: u64, ap: u64, cow: bool) -> u64 {
    let lo = ((d & 0xFFF) & !(0b11 << 6)) | (ap << 6);
    (d & PA_MASK) | lo | (d & HI_ATTR) | if cow { COW_BIT } else { 0 }
}

pub const VMA_R: u8 = 1;
pub const VMA_W: u8 = 2;
pub const VMA_X: u8 = 4;

/// 一段虚拟地址区间。permission 由 flags 决定；grow 描述按需增长方向：
///   0 = 固定；+1 = 向上长（数据段，end 向 limit 推进）；
///   -1 = 向下长（栈，start 向 limit 压）。
#[derive(Clone, Copy)]
pub struct Vma {
    pub start: u64,
    pub end: u64,
    /// 可增长到的极限：向上长是上限，向下长是下限，固定则等于 end
    pub limit: u64,
    pub flags: u8,
    pub grow: i8,
}

impl Vma {
    pub const EMPTY: Vma = Vma { start: 0, end: 0, limit: 0, flags: 0, grow: 0 };

    /// va 是否落在这段的可访问范围（对向下长的栈，含 VMA 下限到当前已映射上界）
    pub fn covers(&self, va: u64) -> bool {
        if self.grow < 0 {
            va >= self.limit && va < self.end
        } else if self.grow > 0 {
            va >= self.start && va < self.limit
        } else {
            va >= self.start && va < self.end
        }
    }

    pub fn writable(&self) -> bool {
        self.flags & VMA_W != 0
    }

    pub fn executable(&self) -> bool {
        self.flags & VMA_X != 0
    }
}

pub const VMA_MAX: usize = 13;

/// 用户段布局（虚拟地址 = 物理地址，恒等映射）
/// 任务 A 占第一个 2 MiB 块，任务 B 占第二个 —— 目前共用一张 TTBR0 页表，
/// 靠不同虚拟区间分开，真正的地址空间隔离留到"每任务一张页表"。
pub mod slot_a {
    pub const CODE: u64 = 0x4440_0000;
    pub const STACK_BASE: u64 = 0x4440_2000;
    pub const STACK_TOP: u64 = 0x4440_3000;
}

pub mod slot_b {
    pub const CODE: u64 = 0x4460_0000;
    pub const STACK_BASE: u64 = 0x4460_2000;
    pub const STACK_TOP: u64 = 0x4460_3000;
}

/// 兼容旧名字（第一个槽）
/// 每任务统一使用的用户虚拟地址布局（VA 固定、PA 各自独立）
/// 这样用户程序链接地址不用变，任务之间却互不可见 —— 切换页表就够了。
pub mod user_va {
    pub const CODE: u64 = 0x4440_0000;      // 1 页，EL0 只读可执行（W^X 的 X）
    pub const CODE_SIZE: u64 = 0x4000;      // 代码 VMA 4 页（P4-6 放开，给 C 程序和链接器用）
    pub const GUARD: u64 = 0x4440_4000;     // 不映射，越界立刻 fault
    pub const DATA: u64 = 0x4440_5000;      // 数据 VMA 起点，EL0 可读写不可执行
    pub const DATA_SIZE: u64 = 0x1000;      // 初始映射 1 页，其余按需增长
    pub const DATA_LIMIT: u64 = 0x2_0000;   // 数据 VMA 上限 128 KiB（32 页）
    pub const DATA_MAX: u64 = DATA + DATA_LIMIT;
    pub const STACK_VMA_LOW: u64 = 0x444E_0000; // 栈 VMA 下限（最多长到 64 KiB）
    pub const STACK_BASE: u64 = 0x444E_F000;    // 初始只映射栈顶 1 页
    pub const STACK_TOP: u64 = 0x444F_0000;
    /// P4-6 动态链接：库区（0x4442_5000..0x444E_0000 的前段留给共享库）
    pub const LIB_TEXT: u64 = 0x4442_5000;   // .so 的代码段起点（EL0 只读可执行）
    pub const LIB_TEXT_SIZE: u64 = 0x3000;   // 最多 12 KiB
    pub const LIB_DATA: u64 = 0x4442_8000;   // .so 的数据段起点（EL0 可读写）
    pub const LIB_DATA_MAX: u64 = 0x4443_0000; // 数据段上限 32 KiB
    /// 库槽数量：每槽 12 KiB 代码 + 32 KiB 数据，相邻槽间隔 0xB000
    // EL0 链接器：内核把 .so 原文摊在这块，用户态自己解析、自己打重定位
    /// P5-5 应用框架：用户窗口的帧缓冲（EL0 可读写，内核 present 时按物理页搬）
    pub const WIN_BUF: u64 = 0x4480_0000;
    /// 2 MiB = 512 页：720×480 的窗口（1.38 MB）也放得下
    pub const WIN_BUF_SIZE: u64 = 0x200000;
    pub const WIN_BUF_PAGES: usize = 512;
    pub const LOAD_BUF: u64 = 0x4445_2000;
    pub const LOAD_BUF_SIZE: u64 = 0x4000;   // 16 KiB，够放常见 .so

    pub const LIB_SLOTS: usize = 4;
    pub const LIB_SLOT_STRIDE: u64 = 0xB000;
    /// 第 slot 个库槽的（代码起点, 数据起点）；库按链接地址 0x4442_5000 装进槽需平移
    pub const fn lib_slot(slot: usize) -> (u64, u64) {
        let t = LIB_TEXT + (slot as u64) * LIB_SLOT_STRIDE;
        (t, t + LIB_TEXT_SIZE)
    }
}

pub const USER_CODE: u64 = slot_a::CODE;
pub const USER_STACK_BASE: u64 = slot_a::STACK_BASE;
pub const USER_STACK_TOP: u64 = slot_a::STACK_TOP;

/// 描述符拼装。kind: 0b01 = 块（L1/L2），0b11 = 页（L3）
#[inline]
fn desc(pa: u64, kind: u64, attr: u64, ap: u64, pxn: u64, uxn: u64) -> u64 {
    pa | kind | (attr << 2) | (ap << 6) | (0b11 << 8) | (1 << 10) | (pxn << 53) | (uxn << 54)
}

/// 表描述符：有效 + 表，指向下一级
#[inline]
fn table_desc(pa: u64) -> u64 {
    pa | 0b11
}

pub fn init() {
    unsafe {
        let l1 = &mut L1_TABLE.0;
        let l2 = &mut L2_RAM.0;
        let l3a = &mut L3_USER_A.0;
        let l3b = &mut L3_USER_B.0;
        for e in l1.iter_mut() {
            *e = 0;
        }
        for e in l2.iter_mut() {
            *e = 0;
        }
        for e in l3a.iter_mut() {
            *e = 0;
        }
        for e in l3b.iter_mut() {
            *e = 0;
        }

        // [0, 1 GiB)
        // QEMU virt：这一段全是 MMIO（fw_cfg、virtio、GIC、ramfb），按 device 映射。
        // 树莓派：内核自己就在 0 起的 RAM 里，必须按 normal 映射才能取指，
        //         只把外设窗口（0x3F00_0000 起 16 MiB）单独标成 device。
        #[cfg(not(any(feature = "rpi3", feature = "rpi4")))]
        {
            l1[0] = desc(0, 0b01, ATTR_DEVICE, AP_EL1_RW, 0, 1);
        }
        #[cfg(any(feature = "rpi3", feature = "rpi4"))]
        {
            let low = &mut L2_LOW.0;
            l1[0] = table_desc(low.as_ptr() as u64);
            for i in 0..512usize {
                let a = (i as u64) << 21;
                if a >= 0x3F00_0000 {
                    low[i] = desc(a, 0b01, ATTR_DEVICE, AP_EL1_RW, 1, 1);
                } else {
                    low[i] = desc(a, 0b01, ATTR_NORMAL, AP_EL1_RW, 0, 0);
                }
            }
        }
        // [1, 2 GiB) 走 L2，为了能细拆用户段
        l1[1] = table_desc(l2.as_ptr() as u64);
        // [2, 4 GiB) 预留 RAM（树莓派没有这段，映射了也不会去碰）
        #[cfg(not(any(feature = "rpi3", feature = "rpi4")))]
        {
            l1[2] = desc(2 << 30, 0b01, ATTR_NORMAL, AP_EL1_RW, 0, 1);
            l1[3] = desc(3 << 30, 0b01, ATTR_NORMAL, AP_EL1_RW, 0, 1);
        }

        // RAM 段：512 个 2 MiB 块，全程 EL1-only
        for i in 0..512 {
            l2[i] = desc((1u64 << 30) + (i as u64) * (2 << 20), 0b01, ATTR_NORMAL, AP_EL1_RW, 0, 1);
        }

        // 0x4440_0000 与 0x4460_0000 分别落在第 34、35 个 2 MiB 块
        let idx_a = ((slot_a::CODE - (1u64 << 30)) / (2 << 20)) as usize; // 34
        let idx_b = ((slot_b::CODE - (1u64 << 30)) / (2 << 20)) as usize; // 35
        l2[idx_a] = table_desc(l3a.as_ptr() as u64);
        l2[idx_b] = table_desc(l3b.as_ptr() as u64);

        // 每个槽：第 0 页代码（EL0 可执行）、第 1 页留空（guard）、第 2 页栈
        l3a[0] = desc(slot_a::CODE, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 0);
        l3a[2] = desc(slot_a::STACK_BASE, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);

        l3b[0] = desc(slot_b::CODE, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 0);
        l3b[2] = desc(slot_b::STACK_BASE, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);

        let table_addr = l1.as_ptr() as u64;

        // MAIR：attr0 = 0xFF 普通可缓存内存；attr1 = 0x04 Device-nGnRnE
        let mair: u64 = 0xFF | (0x04 << 8);

        // TCR：T0SZ=25(39bit VA)，IRGN0/ORGN0=WBWA，SH0=inner，TG0=4KiB，IPS=40bit
        let tcr: u64 = 25 | (1 << 8) | (1 << 10) | (3 << 12) | (2 << 32);

        asm!("msr mair_el1, {}", in(reg) mair);
        asm!("msr tcr_el1, {}", in(reg) tcr);
        asm!("msr ttbr0_el1, {}", in(reg) table_addr);
        asm!("dsb sy");
        asm!("isb");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");

        let mut sctlr: u64;
        asm!("mrs {}, sctlr_el1", out(reg) sctlr);
        sctlr |= (1 << 0) | (1 << 2) | (1 << 12); // M, C, I
        // SPAN(bit23)=0：异常进入 EL1 时不自动置 PSTATE.PAN。
        // cortex-a72 属 ARMv8.0，PAN 是 v8.1 的可选特性，这里不用它，
        // 用户内存的访问控制交给页表 AP 位 + user_ptr_ok 软件校验。
        sctlr &= !(1 << 23);
        asm!("msr sctlr_el1, {}", in(reg) sctlr);
        asm!("isb");
    }
}

/// 把一个 4 GiB 以上的设备窗口（比如 PCIe ECAM）挂进内核页表。
/// QEMU virt 打开 highmem 后 ECAM 落在 0x4010_0000_00，超出内核 0..4 GiB 的常驻映射，
/// 不补这一手，第一次读配置空间就是 synchronous external abort（实测 ESR=0x96000010）。
pub fn map_high_device(base: u64, size: u64) -> bool {
    if base < (1u64 << 32) || base % (2 << 20) != 0 || size == 0 {
        return false;
    }
    let l1_idx = (base >> 30) as usize;
    if l1_idx >= 512 {
        return false;
    }
    let blocks = ((size + (2u64 << 20) - 1) / (2u64 << 20)) as usize;
    let start = ((base >> 21) & 0x1ff) as usize;
    if start + blocks > 512 {
        return false;
    }
    unsafe {
        let l2 = &mut L2_HIGHDEV.0;
        for k in 0..blocks {
            l2[start + k] = desc(base + ((k as u64) << 21), 0b01, ATTR_DEVICE, AP_EL1_RW, 0, 1);
        }
        L1_TABLE.0[l1_idx] = table_desc(l2.as_ptr() as u64);
        asm!("dsb sy");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");
    }
    true
}

pub fn enabled() -> bool {
    let sctlr: u64;
    unsafe { asm!("mrs {}, sctlr_el1", out(reg) sctlr) };
    sctlr & 1 != 0
}

/// 用户指针合法性检查：只允许落在用户代码页或用户栈页内，
/// 且整段不跨页越界。目的是让 syscall 的 buf/len 参数不能反手打穿内核。
pub fn user_ptr_ok(ptr: u64, len: u64) -> bool {
    crate::sched::user_ptr_ok(ptr, len)
}

/// 某个 VA 在当前地址空间里是否真的映射了（查 L3 页描述符）
pub fn mapped(sp: &Space, va: u64) -> bool {
    if !sp.valid() {
        return false;
    }
    let base = user_va::CODE;
    if va < base || va >= base + 0x20_0000 {
        return false;
    }
    pt_at(sp.l3)[((va - base) >> 12) as usize] & 0b11 == 0b11
}

// ---------------- 每任务地址空间 ----------------
//
// 一个地址空间 = 6 页物理内存起步：
//   L1（512 项，复制内核 + 自己的 L1[1] 指向自己的 L2）
//   L2（512 个 2 MiB 项，复制内核，只有覆盖用户段的那一项改指自己的 L3）
//   L3（code / guard / data / stack 四项，按 VA 索引）
//   code 页、data 页、stack 页
//
// P4-2 起 L3 不再"只有三项"：数据 VMA 从 0x44402000 起最多 128 KiB、
// 栈 VMA 到 0x444F0000 向下最多 64 KiB，都只在第一次访问时由 fault() 补页；
// 每个任务起步仍是 6 页，实际用多少长多少。
//
// 所有任务用同一段 VA（0x4440_0000），但 L3 指向各自的物理页。切换任务时
// 换 TTBR0 就是换地址空间，硬件保证任务 A 的指针在任务 B 里打不开。

#[derive(Clone, Copy)]
pub struct Space {
    pub l1: u64,
    pub l2: u64,
    pub l3: u64,
    pub l3w: u64,
    pub code: u64,
    pub data: u64,
    pub stack: u64,
    /// 数据 VMA 已映射到的上界（第一次缺页增长后由 fault() 推进）
    pub data_end: u64,
    /// 栈 VMA 已映射到的下界（向下增长后由 fault() 下压）
    pub stack_low: u64,
    /// 这个地址空间的 VMA 表（代码 / 数据 / 栈；exec 之后重装）
    pub vmas: [Vma; VMA_MAX],
    pub nvma: usize,
}

impl Space {
    pub const EMPTY: Space = Space {
        l1: 0,
        l2: 0,
        l3: 0,
        l3w: 0,
        code: 0,
        data: 0,
        stack: 0,
        data_end: 0,
        stack_low: 0,
        vmas: [Vma::EMPTY; VMA_MAX],
        nvma: 0,
    };

    pub fn valid(&self) -> bool {
        self.l1 != 0
    }
}

fn pt_at(pa: u64) -> &'static mut [u64; 512] {
    unsafe { &mut *(pa as *mut [u64; 512]) }
}

/// 新建一个地址空间（从页帧分配器拿 6 页：3 张表 + code/data/stack 各 1 页）。
pub fn new_space() -> Option<Space> {
    let l1 = crate::frame::alloc()?;
    let l2 = crate::frame::alloc()?;
    let l3 = crate::frame::alloc()?;
    let code = crate::frame::alloc()?;
    let data = crate::frame::alloc()?;
    let stack = crate::frame::alloc()?;

    // 内核页表的镜像：内核代码在 0x4040_0000 必须在新页表里也可见，
    // 否则切完 TTBR0 执行的下一行指令就取不到了。
    let kl1 = unsafe { &L1_TABLE.0 };
    let kl2 = unsafe { &L2_RAM.0 };
    let nl1 = pt_at(l1);
    let nl2 = pt_at(l2);
    let nl3 = pt_at(l3);

    for i in 0..512 {
        nl1[i] = kl1[i];
        nl2[i] = kl2[i];
    }
    nl1[1] = table_desc(l2);

    let idx = ((user_va::CODE - (1u64 << 30)) / (2 << 20)) as usize; // 34
    nl2[idx] = table_desc(l3);


    // 代码：EL0/EL1 都只读但可执行（AP=0b11 + UXN=0）。内核加载镜像时
    // 走的是内核自己那张表的 2 MiB 块映射（EL1 RW），照样写得进去。
    // 这样用户程序改不了自己的代码 —— W^X 的 X 那一半。
    nl3[0] = desc(code, 0b11, ATTR_NORMAL, AP_RO_ALL, 1, 0);
    let g = ((user_va::GUARD - user_va::CODE) >> 12) as usize;
    nl3[g] = 0; // guard：不映射，越界立刻 fault
    let d = ((user_va::DATA - user_va::CODE) >> 12) as usize;
    nl3[d] = desc(data, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1); // 数据：可写不可执行
    let st = ((user_va::STACK_BASE - user_va::CODE) >> 12) as usize; // 0xEF
    nl3[st] = desc(stack, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1); // 栈：可写不可执行

    let mut vmas = [Vma::EMPTY; VMA_MAX];
    vmas[3] = Vma {
        start: user_va::LIB_TEXT,
        end: user_va::LIB_TEXT,          // 库装进来之前是空的
        limit: user_va::LIB_TEXT + user_va::LIB_TEXT_SIZE,
        flags: VMA_R | VMA_X,
        grow: 0,
    };
    vmas[4] = Vma {
        start: user_va::LIB_DATA,
        end: user_va::LIB_DATA,
        limit: user_va::LIB_DATA_MAX,
        flags: VMA_R | VMA_W,
        grow: 0,
    };
    // 库槽 1..4（每槽两个 VMA：代码 3+2k / 数据 4+2k）
    // 同一任务可以同时驻留最多 4 个 .so，dlclose 会把槽连同页一起还回来
    for k in 1..user_va::LIB_SLOTS {
        let (tk, dk) = user_va::lib_slot(k);
        vmas[3 + 2 * k] = Vma {
            start: tk,
            end: tk,
            limit: tk + user_va::LIB_TEXT_SIZE,
            flags: VMA_R | VMA_X,
            grow: 0,
        };
        vmas[4 + 2 * k] = Vma {
            start: dk,
            end: dk,
            limit: dk + (user_va::LIB_DATA_MAX - user_va::LIB_DATA),
            flags: VMA_R | VMA_W,
            grow: 0,
        };
    }
    vmas[0] = Vma {
        start: user_va::CODE,
        end: user_va::CODE + user_va::CODE_SIZE,
        limit: user_va::CODE + user_va::CODE_SIZE,
        flags: VMA_R | VMA_X,
        grow: 0,
    };
    vmas[1] = Vma {
        start: user_va::DATA,
        end: user_va::DATA + user_va::DATA_SIZE,
        limit: user_va::DATA_MAX,
        flags: VMA_R | VMA_W,
        grow: 1,
    };
    // EL0 链接器的镜像缓冲（P4-6 收口：内核只把字节摊出来，重定位交给用户态）
    vmas[3 + 2 * user_va::LIB_SLOTS] = Vma {
        start: user_va::LOAD_BUF,
        end: user_va::LOAD_BUF,
        limit: user_va::LOAD_BUF + user_va::LOAD_BUF_SIZE,
        flags: VMA_R | VMA_W,
        grow: 0,
    };
    vmas[12] = Vma {
        start: user_va::WIN_BUF,
        end: user_va::WIN_BUF,
        limit: user_va::WIN_BUF + user_va::WIN_BUF_SIZE,
        flags: VMA_R | VMA_W,
        grow: 0,
    };
    vmas[2] = Vma {
        start: user_va::STACK_BASE,
        end: user_va::STACK_TOP,
        limit: user_va::STACK_VMA_LOW,
        flags: VMA_R | VMA_W,
        grow: -1,
    };

    Some(Space {
        l1,
        l2,
        l3,
        l3w: 0,
        code,
        data,
        stack,
        data_end: user_va::DATA + user_va::DATA_SIZE,
        stack_low: user_va::STACK_BASE,
        vmas,
        nvma: 5 + 2 * user_va::LIB_SLOTS,
    })
}

/// 用户虚拟地址 → 物理页基址（只认已映射的 L3 页）。动态链接器用它把
/// 重定位值直接写进目标页（内核走物理映射，不受 EL0 权限限制）。
pub fn va_to_pa(sp: &Space, va: u64) -> Option<u64> {
    if !sp.valid() || va < user_va::CODE || va >= user_va::CODE + 0x2000_00 {
        return None;
    }
    let idx = ((va - user_va::CODE) >> 12) as usize;
    let d = pt_at(sp.l3)[idx];
    if d & 0b11 != 0b11 {
        return None;
    }
    Some(d & PA_MASK)
}

/// 在用户页表里给 va 铺一页（已存在就返回原 pa）。ap/uxn 决定权限：
/// 库代码 AP_RO_ALL+UXN0，库数据 AP_ALL_RW+UXN1。
pub fn map_user_page(sp: &mut Space, va: u64, ap: u64, uxn: u64) -> Option<u64> {
    if !sp.valid() || va < user_va::CODE || va >= user_va::CODE + 0x2000_00 {
        return None;
    }
    let idx = ((va - user_va::CODE) >> 12) as usize;
    let d = pt_at(sp.l3)[idx];
    if d & 0b11 != 0b11 {
        let pa = crate::frame::alloc()?;
        unsafe { core::ptr::write_bytes(pa as *mut u8, 0, 0x1000) };
        pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, ap, 1, uxn);
        tlb_flush();
        Some(pa)
    } else {
        Some(d & PA_MASK)
    }
}

/// dlclose：把一个库槽里已经映射的页全还回页帧池，并把两个 VMA 收到空。
/// 返回还掉的页数；页表项一并清掉（否则残留项就是 use-after-free）。
pub fn unmap_lib_slot(sp: &mut Space, slot: usize) -> u32 {
    if slot >= user_va::LIB_SLOTS || !sp.valid() {
        return 0;
    }
    let (t, d) = user_va::lib_slot(slot);
    let end = d + (user_va::LIB_DATA_MAX - user_va::LIB_DATA);
    let mut n = 0u32;
    let mut va = t;
    while va < end {
        let idx = ((va - user_va::CODE) >> 12) as usize;
        if idx < 512 {
            let e = pt_at(sp.l3)[idx];
            if e & 0b11 == 0b11 {
                let pa = e & PA_MASK;
                pt_at(sp.l3)[idx] = 0;
                crate::frame::free(pa);
                n += 1;
            }
        }
        va += 0x1000;
    }
    let ti = 3 + 2 * slot;
    let di = 4 + 2 * slot;
    if ti < sp.nvma {
        sp.vmas[ti].end = sp.vmas[ti].start;
    }
    if di < sp.nvma {
        sp.vmas[di].end = sp.vmas[di].start;
    }
    tlb_flush();
    unsafe {
        core::arch::asm!("dsb ish", "isb");
    }
    n
}

/// EL0 链接器：把镜像缓冲的 4 页铺到用户地址空间（RW），并把 VMA 放满。
/// 只铺一次，重复调用直接返回。
/// P5-5：给 app 窗口铺 64 页 RW 帧缓冲（只在 win_create 时铺一次）
pub fn map_win_buf(sp: &mut Space, pas: &mut [u64; user_va::WIN_BUF_PAGES]) -> bool {
    if !sp.valid() {
        return false;
    }
    let vi = 4 + 2 * user_va::LIB_SLOTS;
    if sp.l3w == 0 {
        let pa = match crate::frame::alloc() { Some(p) => p, None => return false };
        unsafe { core::ptr::write_bytes(pa as *mut u8, 0, 0x1000) };
        sp.l3w = pa;
        let iw = ((user_va::WIN_BUF - (1u64 << 30)) / (2 << 20)) as usize;
        pt_at(sp.l2)[iw] = table_desc(pa);
        tlb_flush();
    }
    let mut va = user_va::WIN_BUF;
    let end = user_va::WIN_BUF + user_va::WIN_BUF_SIZE;
    let mut i = 0usize;
    while va < end {
        let wi = ((va - user_va::WIN_BUF) >> 12) as usize;
        let d = pt_at(sp.l3w)[wi];
        let mapped = if d & 0b11 == 0b11 {
            Some(d & PA_MASK)
        } else {
            match crate::frame::alloc() {
                Some(pa) => {
                    unsafe { core::ptr::write_bytes(pa as *mut u8, 0, 0x1000) };
                    pt_at(sp.l3w)[wi] = desc(pa, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);
                    Some(pa)
                }
                None => None,
            }
        };
        match mapped {
            Some(pa) => {
                if i < pas.len() {
                    pas[i] = pa;
                }
                i += 1;
            }
            None => return false,
        }
        va += 0x1000;
    }
    if vi < sp.nvma {
        if sp.vmas[vi].end < end {
            sp.vmas[vi].end = end;
        }
        sp.vmas[vi].limit = end;
    }
    tlb_flush();
    true
}

pub fn map_load_buf(sp: &mut Space) -> bool {
    if !sp.valid() {
        return false;
    }
    let vi = 3 + 2 * user_va::LIB_SLOTS;
    let mut va = user_va::LOAD_BUF;
    let end = user_va::LOAD_BUF + user_va::LOAD_BUF_SIZE;
    while va < end {
        if map_user_page(sp, va, AP_ALL_RW, 1).is_none() {
            return false;
        }
        va += 0x1000;
    }
    if vi < sp.nvma {
        if sp.vmas[vi].end < end {
            sp.vmas[vi].end = end;
        }
        sp.vmas[vi].limit = end;
    }
    tlb_flush();
    true
}

/// 库区专用：代码页 RO+X、数据页 RW+XN
pub fn map_lib_page(sp: &mut Space, va: u64, executable: bool) -> Option<u64> {
    map_lib_page_ex(sp, va, executable, false)
}

/// EL0 链接器要往 .got.plt 打补丁（它在代码段里），所以映射时可以先给
/// 可写可执行，链接器跑完再调 protect_lib_slot 收回成 RO+X（W^X 的收口）。
pub fn map_lib_page_ex(sp: &mut Space, va: u64, executable: bool, writable: bool) -> Option<u64> {
    if executable {
        if writable {
            map_user_page(sp, va, AP_ALL_RW, 0)
        } else {
            map_user_page(sp, va, AP_RO_ALL, 0)
        }
    } else {
        map_user_page(sp, va, AP_ALL_RW, 1)
    }
}

/// 链接器跑完：槽里代码页一律收回 RO+X，数据页保持 RW+XN。
/// 返回改过的页数。
pub fn protect_lib_slot(sp: &mut Space, slot: usize) -> u32 {
    if slot >= user_va::LIB_SLOTS || !sp.valid() {
        return 0;
    }
    let (t, d) = user_va::lib_slot(slot);
    let end = d + (user_va::LIB_DATA_MAX - user_va::LIB_DATA);
    let mut n = 0u32;
    let mut va = t;
    while va < end {
        let idx = ((va - user_va::CODE) >> 12) as usize;
        if idx < 512 {
            let e = pt_at(sp.l3)[idx];
            if e & 0b11 == 0b11 {
                let pa = e & PA_MASK;
                if va < d {
                    pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_RO_ALL, 1, 0);
                } else {
                    pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);
                }
                n += 1;
            }
        }
        va += 0x1000;
    }
    tlb_flush();
    unsafe {
        core::arch::asm!("dsb ish", "isb");
    }
    n
}

/// 把库区 VMA 的实际上界推进到装进来的那一页（fork / 缺页判断都按 VMA）
pub fn grow_lib_vma(sp: &mut Space, vi: usize, end: u64) {
    if vi < sp.nvma && end > sp.vmas[vi].end {
        sp.vmas[vi].end = end;
    }
}

/// fork：**共享页 + 写时复制**。不再整页 memcpy，而是把父的每个用户页
/// 引用计数 +1，父子两边的 L3 都指向同一物理页；可写页在两边都降级成
/// 只读并打上 COW 标记，谁先写谁在 fault 里复制一页。
/// 只有三张页表是新分配的；用户页一页都不复制 —— fork 立刻变便宜。
pub fn clone_space(sp: &Space) -> Option<Space> {
    if !sp.valid() {
        return None;
    }
    let mut n = new_space()?;
    unsafe {
        // new_space 预分配的 code/data/stack 三页在共享方案里用不上，先还回去
        crate::frame::free(n.code);
        crate::frame::free(n.data);
        crate::frame::free(n.stack);

        let src = pt_at(sp.l3);
        let dst = pt_at(n.l3);
        for i in 0..512usize {
            let d = src[i];
            if d & 0b11 != 0b11 {
                dst[i] = 0;
                continue;
            }
            let pa = d & PA_MASK;
            crate::frame::retain(pa);
            let ap = (d >> 6) & 0b11;
            if ap == AP_ALL_RW {
                // 可写页 → 两边都只读 + COW（PA 必须原样保留）
                let cow = repack_pte(d, AP_RO_ALL, true);
                dst[i] = cow;
                src[i] = cow;
            } else {
                // 只读页（代码）直接共享
                dst[i] = d;
            }
        }
        asm!("dsb sy");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");
    }
    n.vmas = sp.vmas;
    n.nvma = sp.nvma;
    n.data_end = sp.data_end;
    n.stack_low = sp.stack_low;
    // 共享之后固定页字段没有单页含义了，指向父的页只为调试可读
    n.code = sp.code;
    n.data = sp.data;
    n.stack = sp.stack;
    Some(n)
}

/// 释放一个地址空间的所有页：先扫 L3 释放全部用户页（含按需增长的），
/// 再释放三张页表自身。只 free 一次，不清表项会被重复回收。
pub fn drop_space(sp: &Space) {
    if !sp.valid() {
        return;
    }
    unsafe {
        let l3 = pt_at(sp.l3);
        for i in 0..512 {
            let d = l3[i];
            if d & 0b11 == 0b11 {
                crate::frame::free(d & !0xFFF);
            }
            l3[i] = 0;
        }
    }
    if sp.l3w != 0 {
    unsafe {
        let l3w = pt_at(sp.l3w);
        for i in 0..512 {
            let d = l3w[i];
            if d & 0b11 == 0b11 {
                crate::frame::free(d & !0xFFF);
            }
            l3w[i] = 0;
        }
    }
    }
    for pa in [sp.l1, sp.l2, sp.l3, sp.l3w] {
        if pa != 0 {
            crate::frame::free(pa);
        }
    }
}

/// 统计地址空间当前映射的用户页（L3 + 高分页表），单位 4 KiB。
/// 共享页/COW 页会在每个引用它的地址空间里各计一次，任务管理器只对主进程统计。
pub fn resident_pages(sp: &Space) -> usize {
    if !sp.valid() {
        return 0;
    }
    unsafe {
        let mut n = 0usize;
        for table in [sp.l3, sp.l3w] {
            if table == 0 {
                continue;
            }
            let pt = pt_at(table);
            for i in 0..512 {
                if pt[i] & 0b11 == 0b11 {
                    n += 1;
                }
            }
        }
        n
    }
}

fn tlb_flush() {
    unsafe {
        asm!("dsb sy");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");
    }
}

/// 在 VMA 内补一张匿名零页，推进 VMA 的实际边界
unsafe fn map_anon(sp: &mut Space, vi: usize, idx: usize, va: u64) -> bool {
    let pa = match crate::frame::alloc() {
        Some(p) => p,
        None => return false,
    };
    pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);
    let v = &mut sp.vmas[vi];
    if v.grow > 0 {
        if va + 0x1000 > v.end {
            v.end = va + 0x1000;
        }
        sp.data_end = v.end;
    } else if v.grow < 0 {
        if va < v.start {
            v.start = va;
        }
        sp.stack_low = v.start;
    }
    tlb_flush();
    true
}

/// 拆一页 COW：引用计数为 1 时原地把只读改回可写，否则复制一页。
unsafe fn break_cow(sp: &mut Space, idx: usize, d: u64) -> bool {
    let old = d & PA_MASK;
    if crate::frame::refcount(old) <= 1 {
        pt_at(sp.l3)[idx] = repack_pte(d, AP_ALL_RW, false);
        tlb_flush();
        return true;
    }
    let np = match crate::frame::alloc() {
        Some(p) => p,
        None => return false,
    };
    unsafe {
        core::ptr::copy_nonoverlapping(old as *const u8, np as *mut u8, 0x1000);
    }
    pt_at(sp.l3)[idx] = desc(np, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);
    crate::frame::free(old); // 放手父/子共享的那一份
    tlb_flush();
    true
}

/// 用户态缺页 / 写时复制。返回 true = 已修好，重新执行出错那条指令。
///
/// 三种情况：
///   1. 页在 VMA 里但还没映射 → 补一张零页（数据/栈按需增长）
///   2. 页已映射、带 COW 标记、VMA 可写 → 拆 COW（复制或原地解锁）
///   3. 其它（guard 页、VMA 外、只读页被写）→ false，交给故障处理杀任务
pub fn fault(sp: &mut Space, far: u64) -> bool {
    if !sp.valid() {
        return false;
    }
    let va = far & !0xFFF;
    if va < user_va::CODE || va >= user_va::CODE + 0x20_0000 {
        return false;
    }
    let idx = ((va - user_va::CODE) >> 12) as usize;
    let mut vi = None;
    for i in 0..sp.nvma {
        if sp.vmas[i].covers(va) {
            vi = Some(i);
            break;
        }
    }
    let vi = match vi {
        Some(i) => i,
        None => return false,
    };
    let v = sp.vmas[vi];
    let d = pt_at(sp.l3)[idx];
    if d & 0b11 == 0b11 {
        if d & COW_BIT != 0 && v.writable() {
            unsafe { return break_cow(sp, idx, d); }
        }
        return false;
    }
    if !v.writable() && !v.executable() {
        return false;
    }
    if v.executable() && !v.writable() {
        return false; // 代码页固定映射，不存在"缺页增长"
    }
    unsafe { map_anon(sp, vi, idx, va) }
}

/// 只读访问检查：落在 VMA 内且每页都真的映射了
pub fn va_ok_read(sp: &Space, ptr: u64, len: u64) -> bool {
    if len == 0 {
        return true;
    }
    if !sp.valid() {
        return false;
    }
    let last = ptr.saturating_add(len - 1);
    let mut va = ptr & !0xFFF;
    loop {
        if !vma_covers_any(sp, va) || !mapped(sp, va) {
            return false;
        }
        if va >= (last & !0xFFF) {
            return true;
        }
        va = va.saturating_add(0x1000);
    }
}

fn vma_covers_any(sp: &Space, va: u64) -> bool {
    for i in 0..sp.nvma {
        if sp.vmas[i].covers(va) {
            return true;
        }
    }
    false
}

/// 写访问检查 + 自动拆 COW：内核要把数据写进用户缓冲区之前必须调它。
/// 不做这一步，fork 出来的子进程缓冲区还是只读共享页，内核一写就
/// 变成 EL1 Data Abort（EC=0x25）整个停机。
pub fn ensure_writable(sp: &mut Space, ptr: u64, len: u64) -> bool {
    if len == 0 {
        return true;
    }
    if !sp.valid() {
        return false;
    }
    let last = ptr.saturating_add(len - 1);
    let mut va = ptr & !0xFFF;
    loop {
        let mut vi = None;
        for i in 0..sp.nvma {
            if sp.vmas[i].covers(va) {
                vi = Some(i);
                break;
            }
        }
        let vi = match vi {
            Some(i) => i,
            None => return false,
        };
        if !sp.vmas[vi].writable() {
            return false;
        }
        if va < user_va::CODE || va >= user_va::CODE + 0x20_0000 {
            return false;
        }
        let idx = ((va - user_va::CODE) >> 12) as usize;
        let d = pt_at(sp.l3)[idx];
        if d & 0b11 != 0b11 {
            // 还没补页：直接补一张可写零页
            if unsafe { !map_anon(sp, vi, idx, va) } {
                return false;
            }
        } else if d & COW_BIT != 0 {
            if unsafe { !break_cow(sp, idx, d) } {
                return false;
            }
        } else if (d >> 6) & 0b11 != AP_ALL_RW {
            return false; // 只读页（代码）不能当写缓冲
        }
        if va >= (last & !0xFFF) {
            return true;
        }
        va = va.saturating_add(0x1000);
    }
}

/// 把扁平用户程序装进该空间的代码页
pub fn load_image(sp: &Space, bytes: &[u8]) -> Result<(), &'static str> {
    if !sp.valid() {
        return Err("地址空间无效");
    }
    if bytes.is_empty() {
        return Err("内核构建时没有内嵌该用户程序（先 make user）");
    }
    if bytes.len() as u64 > user_va::CODE_SIZE {
        return Err("用户程序超过代码 VMA（16 KiB），拒绝装载");
    }
    let pages = (bytes.len() + 0xFFF) >> 12;
    for p in 0..pages {
        let va = user_va::CODE + (p as u64) * 0x1000;
        let pa = if p == 0 {
            sp.code
        } else {
            match crate::frame::alloc() {
                Some(x) => x,
                None => return Err("页帧池空了，装不下程序"),
            }
        };
        let start = p * 0x1000;
        let n = (bytes.len() - start).min(0x1000);
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr().add(start), pa as *mut u8, n);
            if n < 0x1000 {
                core::ptr::write_bytes((pa as *mut u8).add(n), 0, 0x1000 - n);
            }
            asm!("dc cvau, {}", in(reg) pa);
            asm!("dsb ish");
            if p != 0 {
                let idx = ((va - user_va::CODE) >> 12) as usize;
                pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_RO_ALL, 1, 0);
            }
            asm!("ic ivau, {}", in(reg) va);
        }
    }
    unsafe {
        asm!("dsb ish");
        asm!("isb");
    }
    Ok(())
}

/// 某个用户 VA 已经映射过没有：有就返回物理页，没有返回 None。
/// 多段 ELF 里 .text/.rodata/.data 可能落在同一页上，装载器要复用而不是再分配一页。
fn mapped_phys(sp: &Space, va: u64) -> Option<u64> {
    if va < user_va::CODE || va >= user_va::DATA_MAX {
        return None;
    }
    let idx = ((va - user_va::CODE) >> 12) as usize;
    let d = unsafe { pt_at(sp.l3)[idx] };
    if d & 0b11 == 0b11 {
        Some(d & 0x0000_FFFF_FFFF_F000)
    } else {
        None
    }
}

/// 把 ELF 的 PT_LOAD 段装进地址空间，返回入口点。
///
/// P4-2 起：代码段仍限 1 页（W^X 的 X，避免和 guard 抢位置），
/// 数据段可以是 VMA 内任意多页（按页分配、bss 清零），栈 1 页起步、
/// 之后缺页向下长 —— 这两块由 `fault()` 现场补页。
pub fn load_elf(sp: &mut Space, bytes: &[u8]) -> Result<u64, &'static str> {
    if !sp.valid() {
        return Err("地址空间无效");
    }
    let img = crate::elf::parse(bytes)?;
    crate::elf::dump(&img, bytes.len());

    // v1.0.10：段数不再写死 2。链接脚本怎么切（.text / .data / .rodata / .bss …）
    // 就按几段装，只要每段都落在代码或数据 VMA 里；同一页被多段碰到时复用已映射的
    // 物理页，不重复分配、不覆盖页表项（否则会泄漏页帧、还可能把代码页换成数据页）。
    if img.n > img.segs.len() {
        return Err("PT_LOAD 段数超过解析器上限（8）");
    }

    let mut have_code = false;
    let mut code_end = 0u64;

    for i in 0..img.n {
        let sg = &img.segs[i];
        let is_code = sg.vaddr == user_va::CODE;
        let in_data_vma = sg.vaddr >= user_va::DATA
            && sg.vaddr % 0x1000 == 0
            && sg.vaddr.saturating_add(sg.memsz) <= user_va::DATA_MAX;
        if !is_code && !in_data_vma {
            return Err("PT_LOAD 段不在代码页或数据 VMA（0x44405000..0x44425000）内");
        }
        if is_code && (sg.vaddr % 0x1000 != 0) {
            return Err("代码段地址没页对齐");
        }
        if sg.filesz > sg.memsz {
            return Err("filesz 比 memsz 大，ELF 头有问题");
        }
        if sg.off as usize + sg.filesz as usize > bytes.len() {
            return Err("段数据越过文件末尾（文件被截断？）");
        }

        if is_code {
            if sg.flags & crate::elf::PF_X == 0 {
                return Err("代码段没有 PF_X（和只读可执行页对不上）");
            }
            if sg.vaddr < user_va::CODE || sg.vaddr + sg.memsz > user_va::CODE + user_va::CODE_SIZE {
                return Err("代码段越出代码 VMA（CODE..CODE+16 KiB）");
            }
            have_code = true;
            let this_end = sg.vaddr + sg.memsz;
            if this_end > code_end {
                code_end = this_end;
            }
            let pages = ((sg.memsz + 0xFFF) >> 12) as usize;
            for p in 0..pages {
                let va = sg.vaddr + (p as u64) * 0x1000;
                // 第 0 页复用 new_space 预分配的代码页；别的页先看是不是前面某段已经铺过
                let reuse = mapped_phys(sp, va);
                let pa = if va == user_va::CODE {
                    sp.code
                } else if let Some(pa) = reuse {
                    pa
                } else {
                    match crate::frame::alloc() {
                        Some(x) => x,
                        None => return Err("页帧池空了，装不下代码段"),
                    }
                };
                let start = (p as u64) * 0x1000;
                let file_len = sg.filesz.saturating_sub(start).min(0x1000) as usize;
                let zero_len = sg.memsz.saturating_sub(start).min(0x1000) as usize - file_len;
                unsafe {
                    if file_len > 0 {
                        core::ptr::copy_nonoverlapping(
                            bytes.as_ptr().add(sg.off as usize + start as usize),
                            pa as *mut u8,
                            file_len,
                        );
                    }
                    core::ptr::write_bytes((pa as *mut u8).add(file_len), 0, zero_len);
                    asm!("dc cvau, {}", in(reg) pa);
                    asm!("dsb ish");
                    if va != user_va::CODE {
                        let idx = ((va - user_va::CODE) >> 12) as usize;
                        pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_RO_ALL, 1, 0);
                    }
                    asm!("ic ivau, {}", in(reg) va);
                }
            }
            unsafe {
                asm!("dsb ish");
                asm!("isb");
            }
            continue;
        }

        /* 数据段：可写不可执行，按页铺开 */
        if sg.flags & crate::elf::PF_X != 0 {
            return Err("数据段带 PF_X（W^X 不允许把它放进可写页）");
        }
        let pages = ((sg.memsz + 0xFFF) >> 12) as usize;
        for p in 0..pages {
            let va = sg.vaddr + (p as u64) * 0x1000;
            // 第 0 页复用 new_space 预分配的数据页；别的页若前面某段已铺过就接着用
            let reuse = mapped_phys(sp, va);
            let pa = if va == user_va::DATA {
                sp.data
            } else if let Some(pa) = reuse {
                pa
            } else {
                match crate::frame::alloc() {
                    Some(x) => x,
                    None => return Err("页帧池空了，装不下这段数据"),
                }
            };
            let start = (p as u64) * 0x1000;
            let file_len = sg.filesz.saturating_sub(start).min(0x1000) as usize;
            let zero_len = sg.memsz.saturating_sub(start).min(0x1000) as usize - file_len;
            unsafe {
                if file_len > 0 {
                    core::ptr::copy_nonoverlapping(
                        bytes.as_ptr().add(sg.off as usize + start as usize),
                        pa as *mut u8,
                        file_len,
                    );
                }
                core::ptr::write_bytes((pa as *mut u8).add(file_len), 0, zero_len);
                if va != user_va::DATA {
                    let idx = ((va - user_va::CODE) >> 12) as usize;
                    pt_at(sp.l3)[idx] = desc(pa, 0b11, ATTR_NORMAL, AP_ALL_RW, 1, 1);
                }
            }
        }
        /* 数据段铺开后，VMA 的实际上界要跟着推进（fork/COW 都按 VMA 判断） */
        let seg_end = sg.vaddr + sg.memsz;
        if seg_end > sp.vmas[1].end {
            sp.vmas[1].end = seg_end;
        }
        sp.data_end = sp.vmas[1].end;
        tlb_flush();
    }

    if !have_code {
        return Err("没有落在代码页的 PT_LOAD，没法执行");
    }
    if img.entry < user_va::CODE || img.entry >= code_end {
        return Err("入口点不在代码段里");
    }
    Ok(img.entry)
}

/// 切到某个地址空间（不启用 ASID，直接刷全 TLB；任务数少，够用）
pub fn activate(sp: &Space) {
    if !sp.valid() {
        return;
    }
    unsafe {
        asm!("msr ttbr0_el1, {}", in(reg) sp.l1);
        asm!("dsb sy");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");
    }
}

/// 切回内核自己的页表
pub fn activate_kernel() {
    unsafe {
        asm!("msr ttbr0_el1, {}", in(reg) L1_TABLE.0.as_ptr() as u64);
        asm!("dsb sy");
        asm!("tlbi vmalle1is");
        asm!("dsb sy");
        asm!("isb");
    }
}

/// 把用户程序（扁平二进制）拷进指定槽的代码页，并清掉对应 I-cache
pub fn load_user_image(bytes: &[u8], code_page: u64) -> bool {
    if bytes.len() > 0x1000 || code_page != slot_a::CODE && code_page != slot_b::CODE {
        return false;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), code_page as *mut u8, bytes.len());
        asm!("dc cvau, {}", in(reg) code_page);
        asm!("dsb ish");
        asm!("ic ivau, {}", in(reg) code_page);
        asm!("dsb ish");
        asm!("isb");
    }
    true
}

/// 打印当前页表关键项（给 mmu 命令用）
pub fn dump() {
    unsafe {
        crate::println!(
            "  L1[0] = {:#x}   Device, EL1-only",
            L1_TABLE.0[0]
        );
        crate::println!("  L1[1] = {:#x}   → L2（RAM 2MiB 块）", L1_TABLE.0[1]);
        crate::println!("  L2[34] = {:#x}  → 槽 A（0x4440_0000）", L2_RAM.0[34]);
        crate::println!("  L2[35] = {:#x}  → 槽 B（0x4460_0000）", L2_RAM.0[35]);
        crate::println!("  用户 VMA: code 0x4440_0000(1p)  data 0x4440_2000..0x4442_2000(按需)");
        crate::println!("             stack 0x444E_0000..0x444F_0000(向下增长，初始 1 页)");
        crate::println!("  旧静态槽 A: code={:#x} guard={:#x} stack={:#x}",
            L3_USER_A.0[0], L3_USER_A.0[1], L3_USER_A.0[2]);
    }
}

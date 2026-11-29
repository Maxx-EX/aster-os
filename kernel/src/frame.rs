// Aster Kernel — 物理页帧分配器
//
// 池子放在 RAM 的高半段：0x4800_0000 .. 0x5000_0000（128 MiB / 32768 页），
// 正好避开三样东西：
//   · 内核镜像      0x4008_0000 起（引导器）与 0x4020_0000（内核）
//   · 用户旧槽      0x4440_0000 / 0x4460_0000（保留给兼容路径）
//   · framebuffer   0x5000_0000 起 3 MiB（ramfb 直接映射，绝不能借出去）
//
// 位图 1 = 已占用。分配出来的页一律清零 —— 新任务的栈和代码页不能带
// 上一个任务的残留，否则隔离就名存实亡。
#![allow(static_mut_refs)]

use core::arch::asm;

pub const PAGE_SIZE: u64 = 4096;

fn po() -> (u64, u64) {
    (crate::board::ACTIVE.pool_base, crate::board::ACTIVE.pool_end)
}

const POOL_BYTES_MAX: u64 = 128 << 20;
const NPAGES: usize = (POOL_BYTES_MAX / PAGE_SIZE) as usize; // 32768
const WORDS: usize = NPAGES / 64;

static mut BITMAP: [u64; WORDS] = [0; WORDS];
static mut USED: usize = 0;
/// 每页引用计数。COW 之后一页可能被两个地址空间同时指着：
/// 谁是最后一个放手的，谁负责真正清零位图。0 表示不归属任何地址空间。
/// 32 KiB 的 u8 数组，放 .bss 不占镜像。
static mut REF: [u8; NPAGES] = [0; NPAGES];

pub fn init() {
    unsafe {
        for w in BITMAP.iter_mut() {
            *w = 0;
        }
        for r in REF.iter_mut() {
            *r = 0;
        }
        USED = 0;
    }
}

fn set_bit(i: usize, busy: bool) {
    unsafe {
        let w = i / 64;
        let b = i % 64;
        if busy {
            BITMAP[w] |= 1 << b;
        } else {
            BITMAP[w] &= !(1 << b);
        }
    }
}

fn is_busy(i: usize) -> bool {
    unsafe { BITMAP[i / 64] & (1 << (i % 64)) != 0 }
}

fn zero_page(pa: u64) {
    unsafe {
        let p = pa as *mut u64;
        for i in 0..(PAGE_SIZE / 8) as usize {
            core::ptr::write_volatile(p.add(i), 0);
        }
        asm!("dsb ish");
    }
}

/// 分配一页，返回物理地址（恒等映射下与虚拟地址相同）。池空时返回 None。
pub fn alloc() -> Option<u64> {
    unsafe {
        for w in 0..WORDS {
            if BITMAP[w] == u64::MAX {
                continue;
            }
            for b in 0..64 {
                let i = w * 64 + b;
                if !is_busy(i) {
                    set_bit(i, true);
                    unsafe { REF[i] = 1; }
                    USED += 1;
                    let pa = po().0 + (i as u64) * PAGE_SIZE;
                    zero_page(pa);
                    return Some(pa);
                }
            }
        }
    }
    None
}

/// 连续分配 n 页（返回首页地址）。用于将来做大块 DMA 缓冲。
pub fn alloc_pages(n: usize) -> Option<u64> {
    unsafe {
        let mut run = 0usize;
        for i in 0..NPAGES {
            if is_busy(i) {
                run = 0;
            } else {
                run += 1;
                if run == n {
                    let start = i + 1 - n;
                    for k in start..=i {
                        set_bit(k, true);
                        unsafe { REF[k] = 1; }
                        zero_page(po().0 + (k as u64) * PAGE_SIZE);
                    }
                    USED += n;
                    return Some(po().0 + (start as u64) * PAGE_SIZE);
                }
            }
        }
    }
    None
}

/// 释放一页：引用计数减 1，只有减到 0 才真正还回池子。
/// 共享页（COW / 代码页）在别的地址空间还活着时，free 只是放手。
pub fn free(pa: u64) {
    if pa < po().0 || pa >= po().1 || (pa - po().0) % PAGE_SIZE != 0 {
        return;
    }
    let i = ((pa - po().0) / PAGE_SIZE) as usize;
    unsafe {
        if !is_busy(i) {
            return;
        }
        if REF[i] > 1 {
            REF[i] -= 1;
        } else {
            REF[i] = 0;
            set_bit(i, false);
            USED = USED.saturating_sub(1);
        }
    }
}

/// 多一个地址空间开始引用这页（共享代码页 / COW 页）
pub fn retain(pa: u64) {
    if pa < po().0 || pa >= po().1 || (pa - po().0) % PAGE_SIZE != 0 {
        return;
    }
    let i = ((pa - po().0) / PAGE_SIZE) as usize;
    unsafe {
        if is_busy(i) && REF[i] != 0 && REF[i] != 255 {
            REF[i] += 1;
        }
    }
}

/// 这页现在被几个地址空间引用（调试/断言用）
pub fn refcount(pa: u64) -> u8 {
    if pa < po().0 || pa >= po().1 || (pa - po().0) % PAGE_SIZE != 0 {
        return 0;
    }
    let i = ((pa - po().0) / PAGE_SIZE) as usize;
    unsafe { REF[i] }
}

/// 被共享（引用计数 > 1）的页数 —— 用来验证 COW 真的在共享而不是急着拷贝
pub fn shared_pages() -> usize {
    unsafe {
        let mut n = 0;
        for i in 0..NPAGES {
            if is_busy(i) && REF[i] > 1 {
                n += 1;
            }
        }
        n
    }
}

/// (已用页, 总页, 已用字节)
pub fn stats() -> (usize, usize, u64) {
    unsafe { (USED, NPAGES, USED as u64 * PAGE_SIZE) }
}

/// 物理地址是否落在池内且已分配（给调试用）
pub fn owns(pa: u64) -> bool {
    pa >= po().0 && pa < po().1 && is_busy(((pa - po().0) / PAGE_SIZE) as usize)
}

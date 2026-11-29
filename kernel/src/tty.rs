// Aster Kernel — 前台终端（P4-9 的前置）
//
// 内核 shell 独占键盘，用户态程序读不到输入。这里给"前台任务"一个身份：
// 一个任务被 shell 起来（parent == 0）就成为前台，`read(fd=0)` 从键盘字符环
// 取字符；任务退出或被杀时前台身份自动清掉，输入又回到内核 shell。
//
// 这一版是轮询式（没有字符就返回 0，用户态 sleep 20ms 再读）。
// 真阻塞（block + push_char 唤醒）留到输入事件总线那一刀一起换。
#![allow(static_mut_refs)]

static mut FG: u32 = 0;

pub fn set_fg(id: u32) {
    unsafe {
        FG = id;
    }
}

pub fn fg() -> u32 {
    unsafe { FG }
}

/// 任务结束：只有它确实是前台时才清，免得把后来者的身份抹掉
pub fn clear(id: u32) {
    unsafe {
        if FG == id {
            FG = 0;
        }
    }
}

/// 从字符环取最多 out.len() 个字符；返回实际取到的个数（可为 0）
pub fn read(out: &mut [u8]) -> usize {
    // 前台在 EL0 里轮询时内核 shell 是阻塞的，没人调 input::poll —— 这里自己抽一次
    crate::input::poll();
    let mut n = 0usize;
    while n < out.len() {
        match crate::input::read_char() {
            Some(c) => {
                out[n] = c;
                n += 1;
            }
            None => break,
        }
    }
    // 串口（-nographic / TCP :4444）也是输入源：键盘没有时从这里补
    while n < out.len() && crate::uart::rx_ready() {
        if let Some(c) = crate::uart::getc() {
            out[n] = c;
            n += 1;
        }
    }
    n
}

pub fn pending() -> bool {
    crate::input::pending()
}

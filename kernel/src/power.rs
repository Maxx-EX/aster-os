// Aster Kernel — 关机 / 重启（PSCI SYSTEM_OFF / SYSTEM_RESET）
//
// QEMU virt 的 PSCI 走 HVC（-machine virt 默认 conduit=hvc），树莓派走 SMC。
// 这里按板子选：QEMU 用 HVC，其它用 SMC。真机固件不支持时调用会异常返回，
// 那就退回到「屏上写一行字 + wfe」，至少不会假装关机了。

use core::arch::asm;

pub const SYS_OFF: u64 = 0x8400_0008;
pub const SYS_RESET: u64 = 0x8400_0009;

/// 忙等（关机画面上用，不依赖调度器）
fn spin_ms(ms: u64) {
    let t0 = crate::timer::now_ms();
    while crate::timer::now_ms() - t0 < ms {
        core::hint::spin_loop();
    }
}

#[inline]
fn psci(fnid: u64) -> u64 {
    let ret: u64;
    #[cfg(not(any(feature = "rpi3", feature = "rpi4")))]
    unsafe {
        asm!("hvc #0", inout("x0") fnid => ret, lateout("x1") _, lateout("x2") _, lateout("x3") _);
    }
    #[cfg(any(feature = "rpi3", feature = "rpi4"))]
    unsafe {
        asm!("smc #0", inout("x0") fnid => ret, lateout("x1") _, lateout("x2") _, lateout("x3") _);
    }
    ret
}

/// 关机前的最后一屏：不是弹窗，是整块屏慢慢压暗，中间一行字。
fn farewell(msg: &str, accent: u32) {
    let w = crate::fb::width();
    let h = crate::fb::height();
    if w == 0 {
        return;
    }
    // 三段压暗，让屏幕有个"呼吸"的收尾，而不是瞬间黑掉
    for step in 0..3 {
        let a = 60 + step * 60;
        crate::fb::blend_rect(0, 0, w, h, 0x000000, a.min(200));
        crate::fb::present();
        spin_ms(90);
    }
    crate::fb::fill_rect(0, 0, w, h, 0x0a0c10);
    // 一圈细环 + 中间的字，颜色沿用系统强调色
    let cx = w as i32 / 2;
    let cy = h as i32 / 2 - 40;
    crate::fb::circle(cx, cy, 30, accent, 26);
    crate::fb::circle(cx, cy, 28, accent, 60);
    crate::fb::circle(cx, cy, 4, 0xffffff, 200);
    let tw = crate::fb::text_len_ui(msg);
    crate::fb::draw_text_ui((w - tw) / 2, (cy + 60) as u32, msg, 0xd8dce3);
    let sub = "ASTER · 无定工作室";
    let sw = crate::fb::text_len_ui(sub);
    crate::fb::draw_text_ui((w - sw) / 2, (cy + 84) as u32, sub, 0x5a6270);
    crate::fb::present();
    spin_ms(600);
}

pub fn poweroff() -> ! {
    crate::println!("[POWER] 关机（PSCI SYSTEM_OFF）");
    farewell("正在关机", 0x6aa0ff);
    let _ = psci(SYS_OFF);
    crate::println!("[POWER] 固件没接受 SYSTEM_OFF，停在原地");
    loop {
        unsafe { asm!("wfe") };
    }
}

pub fn reboot() -> ! {
    crate::println!("[POWER] 重启（PSCI SYSTEM_RESET）");
    farewell("正在重启", 0xffc14d);
    let _ = psci(SYS_RESET);
    crate::println!("[POWER] 固件没接受 SYSTEM_RESET，停在原地");
    loop {
        unsafe { asm!("wfe") };
    }
}

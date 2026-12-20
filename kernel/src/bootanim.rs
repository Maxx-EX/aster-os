// Aster Kernel — 开机动画（星芒点亮 → 散去）
//
// 设计原则：只有一件事在动。深空底色、中心一点光、六个尖依次长出来、
// 全部亮起后缓慢自转、系统名淡入，最后整束光放大散开。
// 不做网格、不做粒子雨、不做圆环叠加 —— 越克制越像"系统"，而不是一个特效。
//
// 时间轴（2400 ms）：
//   0–200      黑场里亮起一个点
//   200–1100   六个尖依次从中心长出（每个错开 90 ms），尖端细、根部略宽
//   1100–1600  完整星芒缓慢自转
//   1600–2100  系统名与副标题淡入
//   2100–2400  星芒放大散开 + 整屏过渡到桌面底色
#![allow(static_mut_refs)]

use crate::{fb, timer};

/// sin(0..90°) × 1000
static SIN: [i32; 91] = [0, 17, 35, 52, 70, 87, 105, 122, 139, 156, 174, 191, 208, 225, 242, 259, 276, 292, 309, 326, 342, 358, 375, 391, 407, 423, 438, 454, 469, 485, 500, 515, 530, 545, 559, 574, 588, 602, 616, 629, 643, 656, 669, 682, 695, 707, 719, 731, 743, 755, 766, 777, 788, 799, 809, 819, 829, 839, 848, 857, 866, 875, 883, 891, 899, 906, 914, 921, 927, 934, 940, 946, 951, 956, 961, 966, 970, 974, 978, 982, 985, 988, 990, 993, 995, 996, 998, 999, 999, 1000, 1000];

fn sin_deg(d: i32) -> i32 {
    let mut d = d % 360;
    if d < 0 {
        d += 360;
    }
    match d {
        0..=90 => SIN[d as usize],
        91..=180 => SIN[(180 - d) as usize],
        181..=270 => -SIN[(d - 180) as usize],
        _ => -SIN[(360 - d) as usize],
    }
}

fn cos_deg(d: i32) -> i32 {
    sin_deg(d + 90)
}

fn mix(bg: u32, fg: u32, a: u32) -> u32 {
    let a = a.min(255);
    let r = (((bg >> 16) & 0xff) * (255 - a) + ((fg >> 16) & 0xff) * a) / 255;
    let g = (((bg >> 8) & 0xff) * (255 - a) + ((fg >> 8) & 0xff) * a) / 255;
    let b = ((bg & 0xff) * (255 - a) + (fg & 0xff) * a) / 255;
    (r << 16) | (g << 8) | b
}

/// 扫描线填三角形，边缘 1 px 混合
fn tri(ax: i32, ay: i32, bx: i32, by: i32, cx: i32, cy: i32, color: u32, a: u32) {
    let ymin = ay.min(by).min(cy);
    let ymax = ay.max(by).max(cy);
    let mut y = ymin;
    while y <= ymax {
        let yc = y + 1;
        let mut xs = [0i32; 3];
        let mut n = 0usize;
        for (x1, y1, x2, y2) in [(ax, ay, bx, by), (bx, by, cx, cy), (cx, cy, ax, ay)] {
            if y1 == y2 {
                continue;
            }
            let (lo, hi, xlo, xhi) = if y1 < y2 { (y1, y2, x1, x2) } else { (y2, y1, x2, x1) };
            if yc >= lo && yc < hi {
                let x = xlo + (xhi - xlo) * (yc - lo) / (hi - lo);
                if n < 3 {
                    xs[n] = x;
                    n += 1;
                }
            }
        }
        if n >= 2 {
            let mut lo = xs[0];
            let mut hi = xs[0];
            let mut k = 1;
            while k < n {
                lo = lo.min(xs[k]);
                hi = hi.max(xs[k]);
                k += 1;
            }
            let mut x = lo;
            while x <= hi {
                if x >= 0 {
                    fb::blend_px(x as u32, y as u32, color, a);
                }
                x += 1;
            }
        }
        y += 1;
    }
}

/// 一段花瓣：沿半径 r0→r1，半宽从 w0 收到 w1
fn seg(cx: i32, cy: i32, ang: i32, r0: i32, r1: i32, w0: i32, w1: i32, color: u32, a: u32) {
    if a == 0 || r1 <= r0 {
        return;
    }
    let c = cos_deg(ang);
    let s = sin_deg(ang);
    let nx = -s;
    let ny = c;
    let ax = cx + r0 * c / 1000;
    let ay = cy + r0 * s / 1000;
    let bx = cx + r1 * c / 1000;
    let by = cy + r1 * s / 1000;
    let a1x = ax + w0 * nx / 1000;
    let a1y = ay + w0 * ny / 1000;
    let a2x = ax - w0 * nx / 1000;
    let a2y = ay - w0 * ny / 1000;
    let b1x = bx + w1 * nx / 1000;
    let b1y = by + w1 * ny / 1000;
    let b2x = bx - w1 * nx / 1000;
    let b2y = by - w1 * ny / 1000;
    tri(a1x, a1y, b1x, b1y, b2x, b2y, color, a);
    tri(a1x, a1y, b2x, b2y, a2x, a2y, color, a);
}

/// 一层瓣：从 r0 到 r1，宽度沿半径连续收窄，按半径切段绘制避免长条填充误差
fn layer(cx: i32, cy: i32, ang: i32, r0: i32, r1: i32, wmid: i32, color: u32, a: u32) {
    let len = r1 - r0;
    if len <= 2 || a == 0 {
        return;
    }
    let w0 = wmid.max(1);
    let w1 = (wmid / 6).max(1);
    seg(cx, cy, ang, r0, r1, w0, w1, color, a);
}

/// 一根完整的尖：宽光晕 + 主色 + 细亮芯，三层叠加出边缘柔和、中心发亮的效果
fn blade_at(cx: i32, cy: i32, ang: i32, r0: i32, r1: i32, k: u32) {
    let len = r1 - r0;
    if len <= 2 || k == 0 {
        return;
    }
    let wb = (len / 11).max(4);
    layer(cx, cy, ang, r0, r1, wb * 2, 0x4f7ec0, (52 * k) / 255);
    layer(cx, cy, ang, r0, r1, wb, fb::ACCENT, (150 * k) / 255);
    layer(cx, cy, ang, r0, r1, (wb / 2).max(1), 0xdaeaff, (80 * k) / 255);
}

fn grad(top: u32, bot: u32, y: i32, y0: i32, h: i32) -> u32 {
    let i = (y - y0).clamp(0, h);
    mix(top, bot, (i * 255 / h.max(1)) as u32)
}

fn base_layer(w: u32, h: u32) {
    fb::fill_rect(0, 0, w, h, 0xf7f9fd);
    fb::vgrad(0, 0, w, h, 0xfbfdff, 0xe9f0fa);
}

/// 画某一时刻的画面（el 毫秒）。play 和 bootframe 共用这一份，保证两者一致
fn frame(el: i32, w: u32, h: u32, cx: i32, cy: i32, bs: i32) {
    let bx = cx - bs / 2;
    let by = cy - bs / 2;

    fb::vgrad(
        bx as u32,
        by as u32,
        bs as u32,
        bs as u32,
        grad(0xfbfdff, 0xe9f0fa, by, 0, h as i32),
        grad(0xfbfdff, 0xe9f0fa, by + bs, 0, h as i32),
    );
    // 贴身一小团光雾，随动画轻微呼吸
    let pulse = sin_deg(el * 180 / 2400) + 1000;
    let pa = (6 + pulse * 5 / 2000) as u32;
    fb::circle(cx, cy, 64, 0x2f6bed, pa);
    fb::circle(cx, cy, 40, 0x5b8cf5, pa + 6);

    // 六个尖依次生长；生长中尖端带一个光点当"笔尖"，长完后光点收掉
    let mut k = 0;
    while k < 6 {
        let t_k = ((el - 200 - k * 90).clamp(0, 660) as i32) * 1000 / 660;
        if t_k > 0 && el < 2100 {
            let ease = 1000 - (1000 - t_k) * (1000 - t_k) / 1000;
            let rk = 6 + 126 * ease / 1000;
            let ang = k * 60 + el * 22 / 1000;
            blade_at(cx, cy, ang, 0, rk, 255);
            if t_k < 950 && rk > 10 {
                let tipx = cx + rk * cos_deg(ang) / 1000;
                let tipy = cy + rk * sin_deg(ang) / 1000;
                fb::circle(tipx, tipy, 5, 0x2f6bed, 46);
                fb::circle(tipx, tipy, 2, 0xffffff, 235);
            }
        }
        k += 1;
    }

    // 中心光核
    let core = if el < 200 { (el * 5 / 200).max(1) } else { 5 };
    fb::circle(cx, cy, (core + 26) as u32, 0x2f6bed, 22);
    fb::circle(cx, cy, (core + 10) as u32, 0x9dc0ff, 150);
    fb::circle(cx, cy, core as u32, 0x2f6bed, 255);

    // 最后 200ms 让背景逐渐融到桌面色，切换时不硬跳
    if el > 2200 {
        let fa = ((el - 2200).clamp(0, 200) * 200 / 200) as u32;
        fb::blend_rect(0, 0, w, h, 0xf7f9fd, fa);
    }

    // 收尾：六瓣各自沿自己的方向抽出去，同时缩短、淡出 —— 比整体放大更像"散开"
    if el > 2100 {
        let s = (el - 2100).clamp(0, 300) as i32 * 1000 / 300;
        let travel = 210 * s / 1000;
        let len = 132 * (1000 - s) / 1000;
        let k_a = 255 - 255 * s / 1000;
        if k_a > 3 && len > 2 {
            let mut k = 0;
            while k < 6 {
                let ang = k * 60 + el * 22 / 1000;
                blade_at(cx, cy, ang, travel, travel + len, k_a as u32);
                k += 1;
            }
        }
    }

    // 系统名：下方纯色区，按渐变背景精确混色
    let t_a1 = ((el - 1600).clamp(0, 360) as i32 * 255 / 360) as u32;
    let t_a2 = ((el - 1820).clamp(0, 360) as i32 * 255 / 360) as u32;
    if t_a1 > 3 {
        let up = (8 * (255 - t_a1) / 255) as i32;
        let ty = (h as i32 - 150 + up) as u32;
        let bg1 = grad(0xfbfdff, 0xe9f0fa, ty as i32, 0, h as i32);
        let name = "Aster";
        let tw = fb::text_len(name, 2);
        let tx = (w - tw) / 2;
        fb::draw_text(tx, ty, name, mix(bg1, 0x1b2432, t_a1), 2);

        let sub = "星 芒 · 原 创 内 核 · A R M 6 4";
        let sw = fb::text_len_ui(sub);
        let sx = (w - sw) / 2;
        let bg2 = grad(0xfbfdff, 0xe9f0fa, (ty + 44) as i32, 0, h as i32);
        fb::draw_text_ui(sx, ty + 44, sub, mix(bg2, 0x6b7789, t_a2 * 7 / 10));
    }

    if el > 2280 {
        let k = ((el - 2280) * 255 / 120).min(255) as u32;
        fb::blend_rect(0, 0, w, h, 0xf7f9fd, k);
    }
}

static mut HOLD: bool = false;

/// 冻结桌面刷新：bootframe 画完一帧后停在那儿，直到下一条命令
pub fn set_hold(b: bool) {
    unsafe { HOLD = b };
}

pub fn holding() -> bool {
    unsafe { HOLD }
}

/// 把某一时刻静态画到屏幕上（调试 / 取证用）
pub fn still(ms: i32) {
    if !fb::available() {
        return;
    }
    let w = fb::width();
    let h = fb::height();
    let cx = w as i32 / 2;
    let cy = h as i32 / 2 - 40;
    base_layer(w, h);
    frame(ms.clamp(0, 2399), w, h, cx, cy, 600);
    unsafe { HOLD = true };
}

pub fn play() {
    if !fb::available() {
        return;
    }
    let w = fb::width();
    let h = fb::height();
    let cx = w as i32 / 2;
    let cy = h as i32 / 2 - 40;

    base_layer(w, h);

    let t0 = timer::now_ms();
    let mut next_frame = t0;
    loop {
        let now = timer::now_ms();
        let el = now.saturating_sub(t0) as i32;
        if el >= 2400 {
            break;
        }
        // 60fps 封顶：QEMU TCG 下无节制重绘只会占满 CPU，不会让动画更顺。
        if now < next_frame {
            core::hint::spin_loop();
            continue;
        }
        frame(el, w, h, cx, cy, 600);
        fb::present();
        next_frame = timer::now_ms().saturating_add(16);
    }
    fb::fill_rect(0, 0, w, h, 0xf7f9fd);
    fb::present();
}

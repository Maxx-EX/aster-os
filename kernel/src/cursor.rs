// Aster Kernel — 鼠标光标
//
// 光标不参与桌面重绘：桌面画面是"背景"，光标是叠在上面的一层。
// 移动时只做三件事——把旧位置压住的像素放回去、存下新位置压住的像素、画箭头。
// 这样鼠标移动不需要整屏重画，1024x768 一次全刷要几十毫秒，跟不动手。
#![allow(static_mut_refs)]

use crate::fb;

const FILL_MASK: [u16; 16] = [
    0x8000, 0xc000, 0xf000, 0xf800,
    0xfe00, 0xff00, 0xffc0, 0xffe0,
    0xfc00, 0xce00, 0x8e00, 0x0f00,
    0x0700, 0x0600, 0x0000, 0x0000,
];

const EDGE_MASK: [u16; 16] = [
    0x6000, 0x3800, 0x0c00, 0x0700,
    0x0180, 0x00e0, 0x0030, 0x0010,
    0x03f0, 0x3100, 0x7180, 0xd080,
    0x1880, 0x0980, 0x0f00, 0x0000,
];

static mut X: i32 = 760;
static mut Y: i32 = 600;
/// 光效半径：箭头外面一圈柔和光晕（鼠标跟随光效）
const GLOW: i32 = 22;
const PATCH: usize = (GLOW as usize) * 2 + 16;
static mut SAVED: [[u32; PATCH]; PATCH] = [[0; PATCH]; PATCH];
static mut VISIBLE: bool = false;

/// 桌面要重绘了：先把旧箭头擦回背景，再让整屏重画覆盖。
/// 只置一个 false 是不够的——旧的箭头像素还留在后台帧里，
/// 随后一次 present 就会把它推到屏幕上，形成"一串光标"的残影。
/// 整屏重画之前用：丢掉已保存的底图，但**不要**把它写回屏幕。
/// 否则开机那一刻存下的旧底图（Splash 字样）会在桌面画好之后被贴回去，
/// 屏幕上就残留一块"Aster"。VISIBLE=false 之后下一拍 update 会重新 save 最新底图。
pub fn forget() {
    unsafe {
        VISIBLE = false;
    }
}

pub fn invalidate() {
    unsafe {
        if VISIBLE {
            restore();
            VISIBLE = false;
        }
    }
}

pub fn visible() -> bool {
    unsafe { VISIBLE }
}

fn inside(x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < fb::width() as i32 && y < fb::height() as i32
}

fn save() {
    unsafe {
        for r in 0..PATCH {
            for c in 0..PATCH {
                let x = X + c as i32 - GLOW;
                let y = Y + r as i32 - GLOW;
                SAVED[r][c] = if inside(x, y) { fb::read_px(x as u32, y as u32) } else { 0 };
            }
        }
    }
}

fn restore() {
    unsafe {
        for r in 0..PATCH {
            for c in 0..PATCH {
                let x = X + c as i32 - GLOW;
                let y = Y + r as i32 - GLOW;
                if inside(x, y) {
                    fb::write_px(x as u32, y as u32, SAVED[r][c]);
                }
            }
        }
    }
}

/// 柔和光晕：以箭头尖端为圆心，alpha 按平方衰减，颜色跟壁纸光晕同色系
fn glow() {
    unsafe {
        let r2max = (GLOW * GLOW) as f32;
        let mut dy = -GLOW;
        while dy <= GLOW {
            let mut dx = -GLOW;
            while dx <= GLOW {
                let x = X + dx;
                let y = Y + dy;
                if inside(x, y) {
                    let d2 = (dx * dx + dy * dy) as f32;
                    if d2 < r2max {
                        let t = 1.0 - d2 / r2max;
                        let a = (t * t * 0.55 * 255.0) as u32;
                        if a > 2 {
                            let base = fb::read_px(x as u32, y as u32);
                            let br = (base >> 16) & 0xff;
                            let bg = (base >> 8) & 0xff;
                            let bb = base & 0xff;
                            // 浅色主题：光晕改成冷色淡影（减色），加色白圈在白底上会糊成一团
                            let nr = br.saturating_sub((70u32 * a) / 255);
                            let ng = bg.saturating_sub((46u32 * a) / 255);
                            let nb = bb.saturating_sub((14u32 * a) / 255);
                            fb::write_px(x as u32, y as u32, (nr << 16) | (ng << 8) | nb);
                        }
                    }
                }
                dx += 1;
            }
            dy += 1;
        }
    }
}

fn paint() {
    glow();
    unsafe {
        for r in 0..16usize {
            let er = EDGE_MASK[r];
            let fr = FILL_MASK[r];
            if er == 0 && fr == 0 {
                continue;
            }
            for c in 0..16usize {
                let bit = 0x8000u16 >> c;
                let x = X + c as i32;
                let y = Y + r as i32;
                if x < 0 || y < 0 {
                    continue;
                }
                if er & bit != 0 {
                    fb::write_px(x as u32, y as u32, 0x2a3444);
                } else if fr & bit != 0 {
                    fb::write_px(x as u32, y as u32, 0xffffff);
                }
            }
        }
    }
    // 热点标记：在 (X,Y) 精确位置画一枚 5px 的准星点。
    // 箭头尖端本来就落在这一点，但 16px 的箭头 + 22px 光晕会让人下意识把"箭头/光晕中心"当落点，
    // 结果点击总差十几个像素。点在这里，眼睛有地方可对。
    unsafe {
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let d2 = dx * dx + dy * dy;
                if d2 > 4 {
                    continue;
                }
                let x = X + dx;
                let y = Y + dy;
                if inside(x, y) {
                    let c = if d2 <= 1 { 0x2f6bed } else { 0xffffff };
                    fb::write_px(x as u32, y as u32, c);
                }
            }
        }
    }
}

/// 跟随鼠标位置重画。返回是否真的动了。
static mut LAST_FRAME: u32 = 0;
/// 上屏节流：鼠标事件一次 8 字节，一次移动就整帧 present 会把 VNC/TCG 拖垮。
/// 20 ms 一帧（≤50 fps），中间的位置只更新坐标，到点再一起上屏。
static mut LAST_MS: u64 = 0;
static mut PENDING: bool = false;

pub fn update() -> bool {
    if !crate::input::mouse_available() {
        return false;
    }
    let (mx, my) = crate::input::mouse_pos();
    let frame = fb::frame();
    unsafe {
        // 位置没动、底图也没重画过，才认为屏幕上的箭头仍然有效
        if VISIBLE && mx == X && my == Y && frame == LAST_FRAME && !PENDING {
            return false;
        }
        let ox = X;
        let oy = Y;
        // 桌面整屏重画过（frame 变了）：底图已换新，绝不能把旧 PATCH 贴回去。
        // 以前这里照旧 restore，而 restore 之后紧接着 save 又把刚贴回的旧像素
        // 当成"新底图"存下 → 一次中毒，此后每帧都在画那块旧 Splash。
        if frame != LAST_FRAME {
            VISIBLE = false;
        }
        if VISIBLE {
            restore();
        }
        X = mx;
        Y = my;
        save();
        paint();
        VISIBLE = true;
        LAST_FRAME = frame;
        // 旧位置和新位置合成一块矩形推上去，别为了 16x16 的光标搬整个 3 MiB
        // 只搬"旧位置 ∪ 新位置"这一块：以前每次动 1 像素都整帧 present，
        // 1024x768 x 4 字节 = 3 MiB 走一遍 virtio-gpu，VNC/TCG 下就是明显的拖影
        let x0 = (ox.min(X) - GLOW).max(0) as u32;
        let y0 = (oy.min(Y) - GLOW).max(0) as u32;
        let x1 = (ox.max(X) + 18 + GLOW).max(0) as u32;
        let y1 = (oy.max(Y) + 18 + GLOW).max(0) as u32;
        let w = x1.saturating_sub(x0);
        let h = y1.saturating_sub(y0);
        let now = crate::timer::now_ms();
        if now.saturating_sub(LAST_MS) >= 12 {
            PENDING = false;
            LAST_MS = now;
            // 只搬光标这一块（旧∪新），1024x768 整帧是 3 MiB，这块通常不到 10 KiB
            fb::present_rect(x0, y0, w, h);
        } else {
            PENDING = true;
        }
    }
    true
}

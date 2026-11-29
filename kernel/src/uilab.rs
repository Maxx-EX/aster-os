// Aster Kernel — "控件"设置页（P5-4 的落地样例）
//
// widgets.rs 负责长相，这里负责状态：点一下 +1、打字进框、选行、点滚动条、
// 开关、弹对话框再关掉。设置窗口第 8 页，鼠标走 ui.rs 的命中，键盘走 ui.rs::handle_lab_keys。
#![allow(static_mut_refs)]

use crate::fb;
use crate::widgets::{self, theme, Bs, List};

static mut CLICKS: u32 = 0;
static mut TEXT: [u8; 48] = [0; 48];
static mut TLEN: usize = 0;
static mut TFOCUS: bool = false;
static mut SEL: usize = 1;
static mut SCROLL: usize = 0;
static mut SB: usize = 0;
static mut TOG: bool = true;
static mut DLG: bool = false;
static mut HOVER: Option<usize> = None;

const ROWS: [&str; 8] = [
    "星芒内核 v0.9.4",
    "ld-aster.so（EL0 链接器）",
    "ash 用户态 shell",
    "virtio-gpu 双缓冲",
    "AFS 只读盘 / 8 MiB",
    "EX3 原创校验",
    "无定工作室",
    "控件库 P5-4",
];
const VIS: usize = 4;

// 布局（相对内容区左上角 cx/cy），hit / draw 共用这一份，别再各写一套
const Y_HDR: i32 = 0;
const Y_BTN: i32 = 46;
const Y_IN: i32 = 98;
const Y_LIST: i32 = 140;
const X_RIGHT: i32 = 310;
const Y_TOG: i32 = 148; // Y_LIST + 8
const Y_SB: i32 = 186; // Y_LIST + 46
const SB_H: i32 = 90;
const LIST_W: i32 = 300;
const LIST_H: i32 = 128; // 4 行 × 30 + 8

fn cx(w: fb::Win) -> i32 {
    w.x + 14 + 118 + 18
}
fn cy(w: fb::Win) -> i32 {
    w.y + 58
}

pub fn dialog_open() -> bool {
    unsafe { DLG }
}

pub fn text() -> &'static str {
    unsafe { core::str::from_utf8(&TEXT[..TLEN]).unwrap_or("") }
}

pub fn set_hover(v: Option<usize>) -> bool {
    unsafe {
        if HOVER != v {
            HOVER = v;
            crate::fb::layer_invalidate(1);
            return true;
        }
        false
    }
}

/// 键盘：输入框聚焦时消费字符；对话框只认回车/ESC。返回"吃掉了吗"
pub fn key(c: u8) -> bool {
    unsafe {
        if DLG {
            if c == b'\r' || c == b'\n' || c == 27 {
                DLG = false;
                return true;
            }
            return false;
        }
        if !TFOCUS {
            return false;
        }
        match c {
            b'\r' | b'\n' => {
                TFOCUS = false;
                true
            }
            0x7F | 0x08 => {
                if TLEN > 0 {
                    TLEN -= 1;
                }
                true
            }
            0x20..=0x7E => {
                if TLEN < TEXT.len() - 1 {
                    TEXT[TLEN] = c;
                    TLEN += 1;
                }
                true
            }
            _ => false,
        }
    }
}

pub enum Act {
    Btn(usize),
    FocusInput,
    Row(usize),
    Sb(usize),
    Toggle,
    DlgOpen,
    DlgOk,
    DlgCancel,
}

/// 对话框几何（相对内容区）
fn dlg_box(w: fb::Win) -> (i32, i32, i32, i32) {
    (cx(w) + 26, cy(w) + 64, 340, 150)
}

pub fn hit(w: fb::Win, x: i32, y: i32) -> Option<Act> {
    let (px, py) = (cx(w), cy(w));
    unsafe {
        if DLG {
            let (dx, dy, dw, dh) = dlg_box(w);
            let bw = 84;
            let bh = 30;
            let by = dy + dh - bh - 14;
            if widgets::inside(dx + dw - bw - 14, by, bw, bh, x, y) {
                return Some(Act::DlgOk);
            }
            if widgets::inside(dx + dw - bw * 2 - 24, by, bw, bh, x, y) {
                return Some(Act::DlgCancel);
            }
            return None;
        }
        // 三个按钮：96×32，间隔 12
        for i in 0..3 {
            let bx = px + i as i32 * 108;
            if widgets::inside(bx, py + Y_BTN, 96, 32, x, y) {
                return Some(Act::Btn(i));
            }
        }
        // 输入框
        if widgets::inside(px, py + Y_IN, 300, 34, x, y) {
            return Some(Act::FocusInput);
        }
        // 列表行
        if x >= px && x <= px + LIST_W && y >= py + Y_LIST + 4 && y <= py + Y_LIST + 4 + LIST_H - 8 {
            let r = ((y - (py + Y_LIST + 4)) / 30) as usize;
            let idx = SCROLL + r;
            if idx < ROWS.len() {
                return Some(Act::Row(idx));
            }
            return None;
        }
        // 滚动条轨道：点哪跳哪（0..=100）
        if x >= px + X_RIGHT - 6 && x <= px + X_RIGHT + 14 && y >= py + Y_SB && y <= py + Y_SB + SB_H {
            let frac = (y - (py + Y_SB)).min(SB_H) * 100 / SB_H;
            return Some(Act::Sb(frac as usize));
        }
        // 开关（药丸 + 左侧文字都算）
        if widgets::inside(px + X_RIGHT, py + Y_TOG, 220, 24, x, y)
        {
            return Some(Act::Toggle);
        }
        // 打开对话框
        if widgets::inside(px + X_RIGHT, py + Y_IN, 110, 30, x, y) {
            return Some(Act::DlgOpen);
        }
    }
    None
}

pub fn hover_at(w: fb::Win, x: i32, y: i32) -> Option<usize> {
    let (px, py) = (cx(w), cy(w));
    if x >= px && x <= px + LIST_W - 4 && y >= py + Y_LIST + 4 && y <= py + Y_LIST + 4 + LIST_H - 8 {
        unsafe {
            let r = ((y - (py + Y_LIST + 4)) / 30) as usize;
            let idx = SCROLL + r;
            if idx < ROWS.len() {
                return Some(idx);
            }
        }
    }
    None
}

pub fn act(a: Act) {
    unsafe {
        match a {
            Act::Btn(_) => CLICKS += 1,
            Act::FocusInput => TFOCUS = true,
            Act::Row(i) => {
                SEL = i;
                TFOCUS = false;
                if i < SCROLL {
                    SCROLL = i;
                } else if i >= SCROLL + VIS {
                    SCROLL = i - VIS + 1;
                }
                let max = ROWS.len() - VIS;
                SB = if max == 0 { 0 } else { SCROLL * 100 / max };
            }
            Act::Sb(p) => {
                SB = p.min(100);
                let max = ROWS.len() - VIS;
                SCROLL = (max * SB / 100).min(max);
            }
            Act::Toggle => TOG = !TOG,
            Act::DlgOpen => DLG = true,
            Act::DlgOk | Act::DlgCancel => DLG = false,
        }
    }
    crate::fb::layer_invalidate(1);
    crate::ui::redraw();
    crate::cursor::invalidate();
}

pub fn draw(w: fb::Win) {
    let blink = (crate::timer::now_ms() / 500) % 2 == 0;
    let (px, py) = (cx(w), cy(w));
    unsafe {
        fb::draw_text_ui(px as u32, (py + Y_HDR) as u32, "控件库 · 按钮 / 输入框 / 列表 / 滚动条 / 对话框", theme::TEXT);
        fb::draw_text_ui(px as u32, (py + Y_HDR + 20) as u32, "全部吃 widgets.rs 的主题 token，换肤改一处就全变", theme::FAINT);

        // 三个按钮
        widgets::button(px, py + Y_BTN, 96, 32, "主按钮", Bs::Focus);
        widgets::button(px + 108, py + Y_BTN, 96, 32, "次按钮", Bs::Idle);
        widgets::button(px + 216, py + Y_BTN, 96, 32, "危险", Bs::Idle);
        fb::draw_text_ui((px + 322) as u32, (py + Y_BTN + 9) as u32, "点击", theme::DIM);
        let cnt = fmt_u32(CLICKS);
        fb::draw_text_ui((px + 352) as u32, (py + Y_BTN + 9) as u32, cnt, theme::OK);

        // 输入框 + 打开对话框
        let t = text();
        let ph = if t.is_empty() { "点一下，键盘直接打进框里" } else { t };
        widgets::input(px, py + Y_IN, 300, 34, ph, TLEN, TFOCUS, blink);
        widgets::button(px + X_RIGHT, py + Y_IN, 110, 30, "打开对话框", Bs::Idle);

        // 开关：药丸在左，状态字在右
        widgets::toggle(px + X_RIGHT, py + Y_TOG, 46, 24, TOG, false);
        fb::draw_text_ui((px + X_RIGHT + 56) as u32, (py + Y_TOG + 4) as u32, if TOG { "已启用" } else { "已关闭" }, theme::DIM);

        // 列表 + 滚动条
        let l = List { rows: &ROWS, sel: SEL, scroll: SCROLL, visible: VIS };
        widgets::list(px, py + Y_LIST, LIST_W, &l, HOVER);
        widgets::scrollbar(px + X_RIGHT, py + Y_SB, SB_H, 100, SB);
        fb::draw_text_ui((px + X_RIGHT + 16) as u32, (py + Y_SB + 4) as u32, "滚动条", theme::FAINT);
        fb::draw_text_ui((px + X_RIGHT + 16) as u32, (py + Y_SB + 28) as u32, "选中", theme::FAINT);
        fb::draw_text_ui((px + X_RIGHT + 46) as u32, (py + Y_SB + 28) as u32, fmt_u32(SEL as u32), theme::TEXT);

        if DLG {
            let (dx, dy, dw, dh) = dlg_box(w);
            widgets::dialog(dx, dy, dw, dh, "对话框", "模态卡片：点「确定」或按回车关掉。");
        }
    }
}

/// 不用 alloc 的十进制：返回静态池里的切片（同一拍内第二次调用会覆盖前一次，
/// 调用方都是"取出来立刻画"，所以够用）
fn fmt_u32(v: u32) -> &'static str {
    unsafe {
        let mut i = 24;
        if v == 0 {
            i = 23;
            NUM_BUF[23] = b'0';
        } else {
            let mut n = v;
            while n > 0 && i > 0 {
                i -= 1;
                NUM_BUF[i] = b'0' + (n % 10) as u8;
                n /= 10;
            }
        }
        core::str::from_utf8_unchecked(&NUM_BUF[i..])
    }
}

static mut NUM_BUF: [u8; 24] = [0; 24];

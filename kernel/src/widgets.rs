// Aster Kernel — 控件库（P5-4）
//
// 一套最小的"能点"的控件：主题 token、按钮、输入框、列表、滚动条、对话框。
// 全是"纯函数 + 纯状态"：绘制只吃传入的状态，命中测试只吃坐标，
// 状态由调用方（uilab / settings / 将来的应用）自己保管。
// 这样同一个控件在桌面、设置面板、用户态 app 的窗口里长得完全一样。
#![allow(dead_code)]

use crate::fb;

/// 主题 token：换肤只改这里。颜色是 XRGB（0xRRGGBB），和 fb 一致。
pub mod theme {
    // 底
    pub const BG: u32 = 0x14161a; // 面板底
    pub const CARD: u32 = 0x1e2126; // 卡片/控件底
    pub const CARD_HI: u32 = 0x24282f; // 悬停底
    pub const CARD_DOWN: u32 = 0x2a3548; // 按下底
    pub const LINE: u32 = 0x2e333a; // 描边
    // 字
    pub const TEXT: u32 = 0xdadde2;
    pub const DIM: u32 = 0x9aa1a9;
    pub const FAINT: u32 = 0x6a7179;
    // 强调
    pub const ACCENT: u32 = 0x5b99ff;
    pub const ACCENT_SOFT: u32 = 0x243a5e;
    pub const OK: u32 = 0x5dd39e;
    pub const WARN: u32 = 0xe2705f;
    // 尺寸
    pub const R: u32 = 9; // 圆角
    pub const PAD: u32 = 14; // 内边距
    pub const ROW: u32 = 30; // 列表行高
    pub const LH: u32 = 15; // 一行字高（draw_text_ui 字号）
}

/// 按钮视觉状态
#[derive(Clone, Copy, PartialEq)]
pub enum Bs {
    Idle,
    Hover,
    Down,
    Focus,
    Disabled,
}

impl Bs {
    fn colors(self) -> (u32, u32, u32) {
        match self {
            Bs::Idle => (theme::CARD, theme::LINE, theme::TEXT),
            Bs::Hover => (theme::CARD_HI, theme::LINE, theme::TEXT),
            Bs::Down => (theme::CARD_DOWN, theme::ACCENT, 0xffffff),
            Bs::Focus => (theme::CARD_HI, theme::ACCENT, theme::TEXT),
            Bs::Disabled => (0x191b1f, 0x262a30, theme::FAINT),
        }
    }
}

pub fn inside(x: i32, y: i32, w: i32, h: i32, mx: i32, my: i32) -> bool {
    mx >= x && mx <= x + w && my >= y && my <= y + h
}

/// 文本在矩形里居中（返回起始 x，太长的按宽度裁剪字面由调用方负责）
pub fn center_x(x: i32, w: i32, text: &str) -> u32 {
    let tw = fb::text_len_ui(text) as i32;
    (x + (w - tw).max(0) / 2).max(x) as u32
}

/// 按钮：底 + 描边 + 居中字。返回它的命中矩形给调用方记状态用。
pub fn button(x: i32, y: i32, w: i32, h: i32, label: &str, s: Bs) -> (i32, i32, i32, i32) {
    let (bg, edge, fg) = s.colors();
    fb::rounded_rect(x, y, w as u32, h as u32, theme::R, bg);
    if s == Bs::Focus || s == Bs::Down {
        // 聚焦/按下：描边加粗成两圈，桌面上远远就看得出来是它
        fb::rounded_rect_alpha(x - 1, y - 1, (w + 2) as u32, (h + 2) as u32, theme::R + 1, edge, 210);
    } else {
        fb::rounded_rect_alpha(x, y, w as u32, h as u32, theme::R, edge, 160);
    }
    let tx = center_x(x, w, label);
    let ty = y + (h - theme::LH as i32) / 2;
    fb::draw_text_ui(tx, ty.max(y) as u32, label, fg);
    (x, y, w, h)
}

/// 小开关（吃药丸形）：on 时滑块靠右、底色强调
pub fn toggle(x: i32, y: i32, w: i32, h: i32, on: bool, hover: bool) -> (i32, i32, i32, i32) {
    let bg = if on { theme::ACCENT } else { if hover { 0x3a4048 } else { 0x2b3038 } };
    fb::rounded_rect(x, y, w as u32, h as u32, (h / 2) as u32, bg);
    let kr = (h - 6) as u32;
    let kx = if on { x + w - 3 - kr as i32 } else { x + 3 };
    fb::circle(kx + kr as i32 / 2, y + h / 2, kr / 2, 0xf2f4f7, 255);
    (x, y, w, h)
}

/// 输入框：底 + 聚焦描边 + 文本 + 光标（show_cursor 由 500ms 闪烁相位决定）
pub fn input(x: i32, y: i32, w: i32, h: i32, text: &str, cursor: usize, focus: bool, show_cursor: bool) {
    fb::rounded_rect(x, y, w as u32, h as u32, theme::R, if focus { 0x1b2027 } else { theme::BG });
    fb::rounded_rect_alpha(x, y, w as u32, h as u32, theme::R, if focus { theme::ACCENT } else { theme::LINE }, if focus { 220 } else { 150 });
    let ty = (y + (h - theme::LH as i32) / 2) as u32;
    let tx = (x + theme::PAD as i32) as u32;
    fb::draw_text_ui(tx, ty, text, if text.is_empty() && !focus { theme::FAINT } else { theme::TEXT });
    if focus && show_cursor {
        // 光标：按前 cursor 个字符的宽度推位置（ASCII 等宽，够用）
        let cx = tx + (cursor as u32) * fb::text_len_ui("M");
        fb::fill_rect(cx, ty + 1, 2, theme::LH, theme::ACCENT);
    }
}

/// 列表：底板 + 每行一条 + 选中高亮 + 右侧细滚动条
pub struct List<'a> {
    pub rows: &'a [&'a str],
    pub sel: usize,
    pub scroll: usize, // 第一行可见的行号
    pub visible: usize, // 可见行数
}

pub fn list(x: i32, y: i32, w: i32, l: &List, hover: Option<usize>) {
    let h = (l.visible as u32 * theme::ROW + 8) as i32;
    fb::rounded_rect(x, y, w as u32, h as u32, theme::R, theme::BG);
    fb::rounded_rect_alpha(x, y, w as u32, h as u32, theme::R, theme::LINE, 150);
    for r in 0..l.visible {
        let idx = l.scroll + r;
        if idx >= l.rows.len() {
            break;
        }
        let ry = y + 4 + r as i32 * theme::ROW as i32;
        if idx == l.sel {
            fb::rounded_rect(x + 4, ry, (w - 8) as u32, theme::ROW, 7, theme::ACCENT_SOFT);
            fb::fill_rect((x + 4) as u32, ry as u32, 3, theme::ROW, theme::ACCENT);
        } else if hover == Some(idx) {
            fb::rounded_rect(x + 4, ry, (w - 8) as u32, theme::ROW, 7, theme::CARD_HI);
        }
        fb::draw_text_ui((x + 18) as u32, (ry + 8) as u32, l.rows[idx], if idx == l.sel { 0xffffff } else { theme::TEXT });
    }
    // 细滚动条：只在条目多于可见行时出现
    if l.rows.len() > l.visible {
        let tx = x + w - 6;
        let th = (h - 10) as u32;
        fb::rounded_rect(tx, y + 5, 3, th, 2, 0x262b32);
        let frac = th * l.visible as u32 / l.rows.len() as u32;
        let knob = frac.max(10);
        let span = (th - knob) as u32 * l.scroll as u32;
        let denom = (l.rows.len() - l.visible).max(1) as u32;
        fb::rounded_rect(tx, y + 5 + (span / denom) as i32, 3, knob, 2, theme::ACCENT);
    }
}

/// 独立滚动条：轨 + 滑块，pos 0..=max
pub fn scrollbar(x: i32, y: i32, h: i32, max: usize, pos: usize) {
    fb::rounded_rect(x, y, 4, h as u32, 2, 0x262b32);
    let knob = 40u32;
    let span = (h as u32).saturating_sub(knob);
    let ky = if max == 0 { 0 } else { (span as usize * pos / max) as u32 };
    fb::rounded_rect(x, y + ky as i32, 4, knob, 2, theme::ACCENT);
}

/// 对话框：卡片 + 阴影 + 标题 + 正文 + 两个按钮（返回"确定"按钮矩形）
pub fn dialog(x: i32, y: i32, w: i32, h: i32, title: &str, body: &str) -> (i32, i32, i32, i32) {
    fb::drop_shadow(x - 4, y - 4, (w + 8) as u32, (h + 8) as u32, theme::R + 2);
    fb::rounded_rect(x, y, w as u32, h as u32, theme::R + 2, 0x1a1d23);
    fb::rounded_rect_alpha(x, y, w as u32, h as u32, theme::R + 2, theme::ACCENT, 120);
    fb::draw_text_ui((x + 18) as u32, (y + 16) as u32, title, 0xffffff);
    fb::fill_rect((x + 16) as u32, (y + 40) as u32, (w - 32) as u32, 1, theme::LINE);
    fb::draw_text_ui((x + 18) as u32, (y + 54) as u32, body, theme::DIM);
    let bw = 84;
    let bh = 30;
    let by = y + h - bh - 14;
    button(x + w - bw - 14, by, bw, bh, "确定", Bs::Focus);
    button(x + w - bw * 2 - 24, by, bw, bh, "取消", Bs::Idle);
    (x + w - bw - 14, by, bw, bh)
}

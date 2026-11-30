// Aster Kernel — 一套色板与几个原子控件（P5-6e）
//
// 设置面板、包页、格式页以前各写各的颜色字面量，改一次配色要翻十个文件。
// 这里把颜色和"卡片 / 胶囊 / 分节标题"收成一处，页面只描述结构，不再挑颜色。
//
// 约定：所有控件都画在窗口坐标系里，只读不写状态；状态由页面自己拿着。
use crate::fb;

pub const BG: u32 = 0x14161a;
pub const CARD: u32 = 0x1c1f25;
pub const CARD_HI: u32 = 0x1e2a3e;
pub const CARD_SEL: u32 = 0x243a5e;
pub const LINE: u32 = 0x2c3138;
pub const TEXT: u32 = 0xdadde2;
pub const SUB: u32 = 0xb9bec6;
pub const MUTED: u32 = 0x9aa1a9;
pub const DIM: u32 = 0x6a7179;
pub const ACCENT: u32 = 0x5b99ff;
pub const OK: u32 = 0x46c46a;
pub const WARN: u32 = 0xe0a34a;
pub const OFF: u32 = 0x555c66;

/// 卡片底板（比窗口底色亮一档，圆角 10）
pub fn card(x: i32, y: i32, w: u32, h: u32) {
    fb::rounded_rect(x, y, w, h, 10, CARD);
    fb::frame_rect(x as u32, y as u32, w, 1, 0x262b32);
}

/// 分节标题：标题 + 右侧说明 + 一条 32px 的强调线，返回正文起点
pub fn section(x: u32, y: u32, title: &str, sub: &str) -> u32 {
    fb::draw_text_ui(x, y, title, TEXT);
    if !sub.is_empty() {
        let tx = x + fb::text_len_ui(title) + 12;
        if tx < fb::width() {
            fb::draw_text_ui(tx, y, sub, DIM);
        }
    }
    fb::fill_rect(x, y + 20, 28, 2, ACCENT);
    y + 30
}

/// 胶囊：选中时蓝底白字，未选中灰底灰字
pub fn chip(x: i32, y: i32, w: u32, h: u32, label: &str, on: bool) {
    fb::rounded_rect(x, y, w, h, h as u32 / 2, if on { CARD_SEL } else { CARD });
    if on {
        fb::frame_rect(x as u32, y as u32, w, h, ACCENT);
    }
    let tw = fb::text_len_ui(label);
    let tx = x as u32 + (w.saturating_sub(tw)) / 2;
    fb::draw_text_ui(tx, y as u32 + (h as u32 - 16) / 2, label, if on { TEXT } else { MUTED });
}

/// 小标签：绿 = 已装/通过，蓝 = 信息，灰 = 中立
pub fn tag(x: i32, y: i32, label: &str, c: u32) {
    let w = fb::text_len_ui(label) + 12;
    fb::rounded_rect(x, y, w, 18, 9, 0x232830);
    fb::draw_text_ui(x as u32 + 6, y as u32 + 3, label, c);
}

/// 进度条（0..=100）
pub fn bar(x: u32, y: u32, w: u32, pct: u32, c: u32) {
    fb::rounded_rect(x as i32, y as i32, w, 8, 4, 0x24282f);
    let fw = (w * pct.min(100)) / 100;
    if fw > 0 {
        fb::rounded_rect(x as i32, y as i32, fw.max(6), 8, 4, c);
    }
}

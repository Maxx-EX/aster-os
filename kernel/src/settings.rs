// Aster Kernel — 设置面板（"系统"窗口的第二形态）
//
// 左边一列导航，右边一页内容。页面都是纯绘制 + 命中测试，没有隐藏状态机：
//   PAGE/WALL 两个全局就是全部状态，命中后改它们再整窗重画。
// 想加一项设置，就在 PAGES 后面加一条、在 draw_page/hit 里各补一个分支。
use crate::fb;

pub const PAGES: usize = 11;
pub const WALLS: usize = 5;

static mut PAGE: usize = 0;
static mut WALL: usize = 0;

pub const NAV: [&str; PAGES] = ["关于", "显示", "权限", "用户", "空间", "更新", "电源", "控件", "监视", "包", "格式"];

/// 导航图标与 NAV 顺序一一对应（tools/genicons.py 生成）
const NAV_ICON: [usize; PAGES] = [
    crate::icons::IC_INFO,
    crate::icons::IC_DISPLAY,
    crate::icons::IC_SHIELD,
    crate::icons::IC_USER,
    crate::icons::IC_DISK,
    crate::icons::IC_UPDATE,
    crate::icons::IC_POWER,
    crate::icons::IC_WIDGETS,
    crate::icons::IC_MONITOR,
    crate::icons::IC_PACKAGE,
    crate::icons::IC_DOC,
];

pub fn page() -> usize {
    unsafe { PAGE }
}

/// 滚轮：正 = 向上滚（v0.9.5 起接 virtio 鼠标 EV_REL REL_WHEEL）。
/// 包页一次滚 3 行、格式页一次翻一页。返回是否真的动了（决定要不要重绘）。
pub fn wheel(dy: i32) -> bool {
    if dy == 0 {
        return false;
    }
    let p = page();
    unsafe {
        match p {
            9 => {
                let step = 3usize;
                let n = crate::shell::pkg_hits(PG_CAT, PG_TAB == 1);
                let rows = PG_ROWS_PER;
                let max_top = if n <= rows { 0 } else { n - 1 };
                let cur = PG_TOP.min(max_top);
                let next = if dy > 0 { cur.saturating_sub(step) } else { (cur + step).min(max_top) };
                if next == cur {
                    return false;
                }
                PG_TOP = next;
                if PG_SEL >= n {
                    PG_SEL = 0;
                }
            }
            10 => {
                // 只有"全部"两组视图才需要翻页；单组视图上下滚选中项
                if FM_GRP == 99 {
                    let want: usize = if dy > 0 { 0 } else { 1 };
                    if want == FM_PAGE {
                        return false;
                    }
                    FM_PAGE = want;
                    FM_SEL = 0;
                } else {
                    let cnt = crate::formats::gcount(FM_GRP as u8) as usize;
                    if cnt == 0 {
                        return false;
                    }
                    let sel = FM_SEL.min(cnt - 1);
                    let next = if dy > 0 { sel.saturating_sub(1) } else { (sel + 1).min(cnt - 1) };
                    if next == sel {
                        return false;
                    }
                    FM_SEL = next;
                }
            }
            _ => return false,
        }
    }
    crate::fb::layer_invalidate(1);
    true
}

pub fn set_page(p: usize) {
    if p < PAGES && (p != 8 || dev_mode()) {
        unsafe { PAGE = p }
    }
}

/// 桌面侧栏“任务”入口：不依赖开发者模式，直接打开任务管理器页。
pub fn open_task_manager() {
    unsafe { PAGE = 8 }
    fb::layer_invalidate(1);
}

pub fn wall() -> usize {
    unsafe { WALL }
}

pub fn run_check() {
    unsafe { CHECKED = true }
    crate::println!("[SET] 检查更新：v0.9 已是最新");
}

pub fn set_wall(i: usize) {
    if i < WALLS {
        unsafe { WALL = i }
    }
}

pub const WALL_NAMES: [&str; WALLS] = ["深空", "暮紫", "松林", "石墨", "星芒金"];

/// 壁纸主题：渐变两端 + 两团光晕的颜色和透明度
pub fn wall_theme(i: usize) -> (u32, u32, u32, u32) {
    match i {
        1 => (0xf8f6ff, 0xeae4fb, 0xd9ccf7, 0xefe9fd),
        2 => (0xf4fbf7, 0xe1f2e8, 0xbfe6d2, 0xecf7f1),
        3 => (0xf8fafc, 0xe9edf2, 0xd5dde7, 0xf0f3f8),
        4 => (0xfffbf3, 0xf6ebd8, 0xf0dcb8, 0xfcf5e7),
        _ => (0xf4f8fe, 0xdde8f6, 0xcfe3ff, 0xe2edfb),
    }
}

pub enum Act {
    Page(usize),
    Wall(usize),
    Poweroff,
    Reboot,
    Su(usize),
    Check,
    DevTap,
}

static mut DEV_MODE: bool = false;
static mut DEV_TAPS: u32 = 0;

pub fn dev_mode() -> bool { unsafe { DEV_MODE } }

pub fn dev_taps() -> u32 { unsafe { DEV_TAPS } }

/// 开机从 AsterFS 读取开发者模式开关；没有磁盘或文件时保持关闭。
pub fn load_dev_mode() {
    let mut buf = [0u8; 32];
    if let Ok(n) = crate::afs::read_file("devmode.cfg", &mut buf) {
        let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
        if text.contains("dev=1") || text.contains("true") {
            unsafe { DEV_MODE = true; }
            crate::println!("[SET] 开发者模式已从 devmode.cfg 恢复");
        }
    }
}

fn save_dev_mode() {
    if crate::afs::write_file("devmode.cfg", b"dev=1\n").is_ok() {
        // 写文件先落块缓存；开发者模式开关必须在关机/重启后仍可恢复。
        let _ = crate::afs::sync();
    }
}

/// 关于页版本号连点：第 7 次激活；已激活后再点直接进监视页。
/// 返回 0=普通点击，1=刚激活，2=已激活。
pub fn dev_tap() -> u8 {
    unsafe {
        if DEV_MODE { return 2; }
        DEV_TAPS += 1;
        if DEV_TAPS >= 7 {
            DEV_MODE = true;
            save_dev_mode();
            return 1;
        }
        0
    }
}

/// "检查更新"点过没有：离线镜像没有远端，点完就是"已是最新"
static mut CHECKED: bool = false;

const NAV_X: i32 = 14;
const NAV_W: i32 = 118;
const NAV_TOP: i32 = 58;
const NAV_H: i32 = 36;
const NAV_GAP: i32 = 4;

fn content_x(w: fb::Win) -> u32 {
    (w.x + NAV_X + NAV_W + 18) as u32
}

pub fn hit(w: fb::Win, x: i32, y: i32) -> Option<Act> {
    // 导航列
    if x >= w.x + NAV_X && x <= w.x + NAV_X + NAV_W {
        for i in 0..PAGES {
            let top = w.y + NAV_TOP + i as i32 * (NAV_H + NAV_GAP);
            if y >= top && y <= top + NAV_H {
                if i == 8 && !dev_mode() {
                    return None;
                }
                return Some(Act::Page(i));
            }
        }
    }
    if page() == 0 {
        let cx = content_x(w) as i32;
        // 只命中“系统版本”那一行（关于页第 3 个 kv，y=w.y+140）
        let ry = w.y + 140;
        if x >= cx && x <= w.x as i32 + w.w as i32 - 16 && y >= ry - 4 && y <= ry + 20 {
            let state = dev_tap();
            return Some(if state != 0 { Act::Page(8) } else { Act::DevTap });
        }
    }
    match page() {
        1 => {
            // 壁纸色卡：2 列 × 3 行
            let cx0 = w.x + NAV_X + NAV_W + 18;
            let cy0 = w.y + 96;
            for i in 0..WALLS {
                let col = (i % 2) as i32;
                let row = (i / 2) as i32;
                let cx = cx0 + col * 160;
                let cy = cy0 + row * 116;
                if x >= cx && x <= cx + 140 && y >= cy && y <= cy + 78 {
                    return Some(Act::Wall(i));
                }
            }
            None
        }
        2 => {
            // 点某一行用户名 = 切到该用户
            let cy0 = w.y + 152;
            for i in 0..crate::auth::count() {
                let cy = cy0 + i as i32 * 34;
                if x >= w.x + 30 && x <= w.x + 300 && y >= cy && y <= cy + 30 {
                    return Some(Act::Su(i));
                }
            }
            None
        }
        3 => {
            // 点账户卡 = 切到该用户
            let cy0 = w.y + 108;
            for i in 0..crate::auth::count() {
                let cy = cy0 + i as i32 * 42;
                if x >= w.x + 140 && x <= w.x + w.w as i32 - 12 && y >= cy && y <= cy + 32 {
                    return Some(Act::Su(i));
                }
            }
            None
        }
        5 => {
            let bx = w.x + NAV_X + NAV_W + 18 + 2;
            let by = w.y + 200;
            if x >= bx && x <= bx + 160 && y >= by && y <= by + 44 {
                return Some(Act::Check);
            }
            None
        }
        6 => {
            let bx = w.x + NAV_X + NAV_W + 30;
            let by = w.y + 120;
            if x >= bx && x <= bx + 150 && y >= by && y <= by + 46 {
                return Some(Act::Poweroff);
            }
            if x >= bx && x <= bx + 150 && y >= by + 60 && y <= by + 106 {
                return Some(Act::Reboot);
            }
            None
        }
        9 => {
            pkg_click(x, y, w);
            return None;
        }
        10 => {
            fmt_click(x, y, w);
            return None;
        }
        _ => None,
    }
}

fn kv(x: u32, y: u32, k: &str, v: &str, c: u32) {
    fb::draw_text_ui(x, y, k, 0x7a8698);
    fb::draw_text_ui(x + 92, y, v, c);
}

fn section(x: u32, y: &mut u32, title: &str) {
    *y = crate::theme::section(x, *y, title, "");
    *y += 4;
}

pub fn draw(w: fb::Win) {
    let active = fb::focus() == 1;
    let _ = active;
    // 导航列底板
    fb::rounded_rect(w.x + NAV_X - 6, w.y + NAV_TOP - 10, NAV_W as u32 + 12, (PAGES as i32 * (NAV_H + NAV_GAP)) as u32 + 6, 10, 0xf5f8fc);
    for i in 0..PAGES {
        let top = w.y + NAV_TOP + i as i32 * (NAV_H + NAV_GAP);
        let sel = page() == i;
        if sel {
            fb::rounded_rect(w.x + NAV_X, top, NAV_W as u32, NAV_H as u32, 8, 0xdce9ff);
            fb::fill_rect((w.x + NAV_X) as u32, top as u32, 3, NAV_H as u32, 0x2f6bed);
        } else {
            fb::rounded_rect(w.x + NAV_X, top, NAV_W as u32, NAV_H as u32, 8, 0xe9eef6);
        }
        let locked = i == 8 && !dev_mode();
        fb::draw_icon(
            (w.x + NAV_X + 8) as u32,
            (top + (NAV_H - 18) / 2) as u32,
            NAV_ICON[i],
            18,
            if sel { 0x8fb8ff } else if locked { 0x4b5158 } else { 0x8e959e },
            255,
        );
        fb::draw_text_ui((w.x + NAV_X + 34) as u32, (top + 10) as u32, NAV[i], if sel { 0x1b2432 } else if locked { 0x555c63 } else { 0x4f5d73 });
    }

    let x = content_x(w);
    let mut y = (w.y + 58) as u32;
    match page() {
        0 => draw_about(w, x, &mut y),
        1 => draw_display(w, x, &mut y),
        2 => draw_perms(w, x, &mut y),
        3 => draw_users(w, x, &mut y),
        4 => draw_storage(w, x, &mut y),
        5 => draw_update(w, x, &mut y),
        6 => draw_power(w, x, &mut y),
        7 => crate::uilab::draw(w),
        8 => draw_monitor(w, x, &mut y),
        9 => draw_pkg(w, x, &mut y),
        10 => draw_formats(w, x, &mut y),
        _ => {}
    }
}

fn draw_about(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "关于本机");
    let (used, total, kb) = crate::frame::stats();
    let up = crate::timer::now_ms() / 1000;
    kv(x, *y, "设备名", "Aster 星芒", 0x1b2432);
    *y += 24;
    kv(x, *y, "型号", "ARM64 · QEMU virt", 0x1b2432);
    *y += 24;
    kv(x, *y, "系统版本", crate::version::FULL, 0x1b2432);
    *y += 24;
    kv(x, *y, "内核版本", crate::update::CURRENT_VER, 0x1b2432);
    *y += 24;
    kv(x, *y, "处理器", "Cortex-A72 (4 核)", 0x1b2432);
    *y += 24;
    let mb = total as u64 * 4 / 1024;
    let s = n(mb);
    kv(x, *y, "内存", s, 0x1b2432);
    *y += 24;
    let s2 = n(used as u64);
    kv(x, *y, "已用页帧", s2, 0x1b2432);
    *y += 24;
    let s3 = n(up);
    kv(x, *y, "已运行", s3, 0x1b2432);
    *y += 18;
    let _ = kb;

    let by = *y + 10;
    fb::fill_rect(x, by, w.w - (x - w.x as u32) - 20, 1, 0xe6ecf4);
    let mut yy = by + 12;
    kv(x, yy, "EX3", crate::ex3::EX3_TAG, 0x12915a);
    yy += 24;
    kv(x, yy, "信任链", "AVP L1/L2/L3 全 PASS", 0x12915a);
    yy += 24;
    kv(x, yy, "用户", crate::auth::current_name(), 0x1b2432);
    yy += 24;
    let fs_name = if crate::blk::available() {
        if crate::board::ACTIVE.blk == crate::board::BlkKind::SdHost { "AsterFS / SDHCI" } else { "AsterFS / virtio-blk" }
    } else { "无磁盘（内嵌模式）" };
    kv(x, yy, "文件系统", fs_name, 0x1b2432);
    if dev_mode() {
        yy += 24;
        kv(x, yy, "开发者模式", "已激活 · 监视/调试页可用", 0x12915a);
        fb::frame_rect(x, w.y as u32 + 137, w.w - (x - w.x as u32) - 20, 46, 0x12915a);
    }
}

fn draw_display(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "背景");
    fb::draw_text_ui(x, *y, "选一套壁纸，点一下立刻换（顶栏与 dock 一起重绘）", 0x7a8698);
    *y += 22;
    let cy0 = (w.y + 96) as u32;
    for i in 0..WALLS {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let cx = x as i32 + col * 160;
        let cy = cy0 as i32 + row * 116;
        let (top, bot, g1, _g2) = wall_theme(i);
        // 色卡：把壁纸的渐变 + 光晕按比例缩进 140x78 的小窗
        fb::rounded_rect(cx, cy, 140, 78, 10, top);
        for k in 0..5u32 {
            let c = fb::lerp(top, bot, (k * k * 4) as u32, 16);
            fb::fill_rect((cx + 2) as u32, (cy + 2 + k as i32 * 15) as u32, 136, 16, c);
        }
        fb::circle(cx + 104, cy + 26, 20, g1, 30);
        fb::fill_rect((cx + 2) as u32, (cy + 50) as u32, 136, 26, 0x1b2432);
        fb::blend_rect((cx + 2) as u32, (cy + 50) as u32, 136, 26, 0x000000, 96);
        fb::draw_text_ui((cx + 10) as u32, (cy + 56) as u32, WALL_NAMES[i], if wall() == i { 0xffffff } else { 0xc4c8ce });
        let sel = wall() == i;
        if sel {
            fb::frame_rect(cx as u32, cy as u32, 140, 78, 0x2f6bed);
            fb::frame_rect((cx + 1) as u32, (cy + 1) as u32, 138, 76, 0x2f6bed);
            fb::circle(cx + 122, cy + 12, 7, 0x2f6bed, 255);
            fb::circle(cx + 122, cy + 12, 3, 0xffffff, 255);
        }
    }
    let mut yy = cy0 + 3 * 116 + 4;
    kv(x, yy, "当前", WALL_NAMES[wall()], 0x1b2432);
    yy += 22;
    kv(x, yy, "分辨率", "1024 × 768 · RGB888", 0x1b2432);
}

fn draw_perms(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "权限");
    fb::draw_text_ui(x, w.y as u32 + 84, "点一行切换到那个用户；root 能改文件属主与模式", 0x7a8698);
    // 表头
    let hd = w.y as u32 + 118;
    fb::draw_text_ui(x + 8, hd, "用户", 0x7a8698);
    fb::draw_text_ui(x + 130, hd, "uid", 0x7a8698);
    fb::draw_text_ui(x + 190, hd, "权限", 0x7a8698);
    fb::draw_text_ui(x + 270, hd, "说明", 0x7a8698);
    fb::fill_rect(x, hd + 22, w.w - (x - w.x as u32) - 20, 1, 0xe6ecf4);
    let cy0 = hd + 34;
    for i in 0..crate::auth::count() {
        let (name, uid) = crate::auth::user(i);
        let cy = cy0 + i as u32 * 34;
        let cur = crate::auth::current_name() == name;
        if cur {
            fb::rounded_rect((x - 2) as i32, cy as i32 - 4, w.w - (x - w.x as u32) - 16, 30, 6, 0xf1f5ff);
        }
        fb::draw_text_ui(x + 8, cy, name, if cur { 0x1b2432 } else { 0x4f5d73 });
        fb::draw_text_ui(x + 130, cy, n(uid as u64), 0x4f5d73);
        let (mode, note) = if uid == 0 { ("r w x", "可管理系统 / 改权限") } else { ("r - -", "只读，不能动别人的文件") };
        fb::draw_text_ui(x + 190, cy, mode, if uid == 0 { 0x12915a } else { 0xb3770f });
        fb::draw_text_ui(x + 270, cy, note, 0x7a8698);
    }
    let mut yy = cy0 + crate::auth::count() as u32 * 34 + 14;
    kv(x, yy, "当前身份", crate::auth::current_name(), 0x1b2432);
    yy += 22;
    yy += 22;
    kv(x, yy, "会话能力", if crate::auth::is_root() { "root：全部" } else { "受限：只读 + 自己的文件" }, 0x1b2432);
    yy += 30;
    fb::fill_rect(x, yy, w.w - (x - w.x as u32) - 20, 1, 0xe6ecf4);
    yy += 12;
    let root = crate::auth::is_root();
    let caps: [(&str, bool); 5] = [
        ("读任意文件", true),
        ("写自己的文件", true),
        ("改文件属主与模式", root),
        ("挂载 / 卸载文件系统", root),
        ("关机与重启", true),
    ];
    for (name, ok) in caps {
        fb::draw_text_ui(x, yy, name, 0x4f5d73);
        let (t, c) = if ok { ("允许", 0x12915a) } else { ("拒绝", 0xd0342f) };
        fb::draw_text_ui(x + 250, yy, t, c);
        yy += 22;
    }
}

fn draw_update(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "更新");
    kv(x, *y, "当前版本", crate::update::CURRENT_VER, 0x1b2432);
    *y += 24;
    kv(x, *y, "更新通道", "稳定 stable", 0x1b2432);
    *y += 24;
    let checked = unsafe { CHECKED };
    kv(x, *y, "上次检查", if checked { "刚刚 · 已是最新" } else { "尚未检查" }, 0x4f5d73);
    *y += 34;
    let bx = x + 2;
    let by = w.y as u32 + 200;
    fb::rounded_rect(bx as i32, by as i32, 160, 44, 10, 0xf1f5ff);
    fb::frame_rect(bx, by, 160, 44, 0x2f6bed);
    fb::draw_text_ui(bx + 44, by + 13, "检查更新", 0x1b2432);
    if checked {
        fb::draw_text_ui(x, by + 58, crate::version::LATEST_NOTE, 0x12915a);
    } else {
        fb::draw_text_ui(x, by + 58, "点一下检查：本机不吃远端，走的是镜像内版本号", 0x7a8698);
    }
}

fn draw_users(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "用户");
    fb::draw_text_ui(x, w.y as u32 + 84, "点一张卡就切过去；账户表来自 AsterFS 的 /etc/passwd", 0x7a8698);
    let cy0 = (w.y + 112) as u32;
    for i in 0..crate::auth::count() {
        let (name, uid) = crate::auth::user(i);
        let cur = crate::auth::current_name() == name;
        let cy = cy0 + i as u32 * 42;
        fb::rounded_rect((x - 8) as i32, (cy - 4) as i32, w.w - (x - w.x as u32) - 4, 34, 8, if cur { 0xdce9ff } else { 0xeef2f9 });
        fb::circle((x + 2) as i32, (cy + 10) as i32, 10, if uid == 0 { 0x2f6bed } else { 0x12915a }, 90);
        fb::draw_text_ui(x + 22, cy + 2, name, 0x1b2432);
        fb::draw_text_ui(x + 120, cy + 2, n(uid as u64), 0x4f5d73);
        if cur {
            fb::draw_text_ui(x + 190, cy + 2, "当前", 0x2f6bed);
        }
    }
    let yy = cy0 + crate::auth::count() as u32 * 42 + 10;
    kv(x, yy, "组", "root(0) / 用户组 = uid", 0x4f5d73);
    kv(x, yy + 24, "提示", "切用户会把权限一并换掉，su 走 auth 模块", 0x7a8698);
}

fn draw_storage(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "空间");
    if let Some(st) = crate::afs::stat() {
        let used = st.blocks - st.free_blocks;
            kv(x, *y, "文件系统", "AsterFS v0", 0x1b2432);
        *y += 24;
        kv(x, *y, "块大小", "4 KiB", 0x1b2432);
        *y += 24;
        let s = n(st.blocks as u64);
        kv(x, *y, "总容量", s, 0x1b2432);
        *y += 24;
        let s2 = n(st.free_blocks as u64);
        kv(x, *y, "空闲块", s2, 0x12915a);
        *y += 24;
        let s3 = n(st.used_inodes as u64);
        kv(x, *y, "inode 已用", s3, 0x1b2432);
        *y += 26;
        // 使用率条
        let bw = w.w - (x - w.x as u32) - 40;
        fb::rounded_rect(x as i32, *y as i32, bw, 14, 7, 0xeef2f9);
        let fill = (bw as u64 * used as u64 / st.blocks as u64) as u32;
        fb::rounded_rect(x as i32, *y as i32, fill.max(6), 14, 7, 0x2f6bed);
        let pct = used as u64 * 100 / st.blocks as u64;
        let mut b2 = [0u8; 24];
        let s4 = n(pct);
        fb::draw_text_ui(x, *y + 20, s4, 0x7a8698);
        fb::draw_text_ui(x + 30, *y + 20, "% 已用", 0x7a8698);
    } else {
        let pi = crate::shell::info();
        kv(x, *y, "文件系统", "内嵌镜像（无盘启动）", 0x1b2432);
        *y += 24;
        kv(x, *y, "内核大小", n(pi.payload_size / 1024), 0x1b2432);
        *y += 24;
        kv(x, *y, "镜像上限", "8 MiB · AsterFS v0 单文件 40 KiB", 0x1b2432);
        *y += 28;
        let (used, total, _) = crate::frame::stats();
        kv(x, *y, "页帧已用", n(used as u64), 0x12915a);
        *y += 24;
        kv(x, *y, "页帧总数", n(total as u64), 0x1b2432);
        *y += 26;
        let bw = w.w - (x - w.x as u32) - 40;
        fb::rounded_rect(x as i32, *y as i32, bw, 14, 7, 0xeef2f9);
        let fill = (bw as u64 * used as u64 / total as u64) as u32;
        fb::rounded_rect(x as i32, *y as i32, fill.max(6), 14, 7, 0x2f6bed);
        let pct = used as u64 * 100 / total as u64;
        let s = n(pct);
        let wpx = fb::text_len_ui(s);
        fb::draw_text_ui(x, *y + 20, s, 0x7a8698);
        fb::draw_text_ui(x + wpx, *y + 20, "% 页帧已用", 0x7a8698);
    }
}

fn draw_power(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "电源");
    fb::draw_text_ui(x, *y, "走 PSCI，QEMU 下是 HVC、树莓派是 SMC", 0x7a8698);
    let by = (w.y + 120) as u32;
    let bx = x + 12;
    fb::rounded_rect(bx as i32, by as i32, 150, 46, 10, 0x3a1e22);
    fb::frame_rect(bx, by, 150, 46, 0x7a3038);
    fb::draw_text_ui(bx + 40, by + 15, "关机", 0xd0342f);
    fb::rounded_rect(bx as i32, (by + 60) as i32, 150, 46, 10, 0x3a3020);
    fb::frame_rect(bx, by + 60, 150, 46, 0x7a6030);
    fb::draw_text_ui(bx + 40, by + 75, "重启", 0xb3770f);
    let mut yy = by + 124;
    kv(x, yy, "提示", "关机/重启前会画完最后一屏", 0x7a8698);
}

/// 极简无分配整数转字符串（no_std 里不引 fmt 省体积）
/// 8 个槽轮着用，同一行里连着转几个数也不会互相覆盖。
static mut NB: [[u8; 24]; 8] = [[0; 24]; 8];
static mut NI: usize = 0;

pub fn n(v: u64) -> &'static str {
    unsafe {
        let slot = NI;
        NI = (NI + 1) & 7;
        let buf = &mut NB[slot];
        let mut i = buf.len();
        let mut x = v;
        if x == 0 {
            i -= 1;
            buf[i] = b'0';
        } else {
            while x > 0 && i > 0 {
                i -= 1;
                buf[i] = b'0' + (x % 10) as u8;
                x /= 10;
            }
        }
        core::str::from_utf8_unchecked(&buf[i..])
    }
}/// 数字 → 文本（no_std 里没有 format!）
fn put_num(out: &mut [u8], mut v: u64) -> usize {
    if v == 0 {
        out[0] = b'0';
        return 1;
    }
    let mut tmp = [0u8; 20];
    let mut n = 0usize;
    while v > 0 {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    for i in 0..n {
        out[i] = tmp[n - 1 - i];
    }
    n
}

fn put_nums3(b: &mut [u8; 40], a: u64, bb: u64, sep: u8) -> usize {
    let mut n = put_num(&mut b[0..20], a);
    b[n] = sep;
    n += 1;
    n += put_num(&mut b[n..n + 20], bb);
    n
}

/// 桌面任务管理器：物理内存、任务列表、CPU 采样和 AFS 占用。
static mut TM_CPU_LAST_MS: u64 = 0;
static mut TM_CPU_LAST_TICKS: [u64; crate::sched::MAX_TASKS] = [0; crate::sched::MAX_TASKS];
static mut TM_CPU_PCT: [u8; crate::sched::MAX_TASKS] = [0; crate::sched::MAX_TASKS];

fn tm_task_name(t: &crate::sched::TaskInfo) -> &str {
    let len = t.name.iter().position(|&b| b == 0).unwrap_or(t.name.len());
    core::str::from_utf8(&t.name[..len]).unwrap_or("task")
}

fn tm_stat_card(x: u32, y: u32, w: u32, h: u32, label: &str, value: &str, sub: &str, accent: u32) {
    crate::theme::card(x as i32, y as i32, w, h);
    fb::draw_text_ui(x + 14, y + 8, label, crate::theme::DIM);
    fb::draw_text(x + 14, y + 24, value, accent, 2);
    fb::draw_text_ui(x + 14, y + 57, sub, crate::theme::DIM);
}

fn draw_monitor(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "任务管理器");

    let (used, total, ubytes) = crate::frame::stats();
    let (tasks, ntasks) = crate::sched::list();
    let now = crate::timer::now_ms();
    let dt = now.saturating_sub(unsafe { TM_CPU_LAST_MS });
    let mut cpu_total = 0u32;

    unsafe {
        if dt >= 250 {
            for i in 0..crate::sched::MAX_TASKS {
                if i < ntasks {
                    let delta = tasks[i].cpu_ticks.saturating_sub(TM_CPU_LAST_TICKS[i]);
                    let pct = delta
                        .saturating_mul(2)
                        .saturating_mul(100)
                        .checked_div(dt)
                        .unwrap_or(0)
                        .min(100) as u8;
                    TM_CPU_PCT[i] = pct;
                    TM_CPU_LAST_TICKS[i] = tasks[i].cpu_ticks;
                } else {
                    TM_CPU_PCT[i] = 0;
                    TM_CPU_LAST_TICKS[i] = 0;
                }
            }
            TM_CPU_LAST_MS = now;
        }
        for i in 0..ntasks {
            cpu_total = cpu_total.saturating_add(TM_CPU_PCT[i] as u32);
        }
    }
    cpu_total = cpu_total.min(100);

    let used_mib = ubytes / 1024 / 1024;
    let total_mib = (total as u64) * 4 / 1024;
    let mem_pct = if total > 0 { (used as u32 * 100) / total as u32 } else { 0 };
    let mut ready = 0u32;
    let mut blocked = 0u32;
    let mut zombies = 0u32;
    for i in 0..ntasks {
        match tasks[i].state {
            0 => ready += 1,
            1 => blocked += 1,
            2 => zombies += 1,
            _ => {}
        }
    }

    let cy = *y;
    let cw = 136u32;
    let gap = 10u32;
    tm_stat_card(x, cy, cw, 74, "内存占用", &n(used_mib), "MiB 已用", crate::theme::ACCENT);
    tm_stat_card(x + (cw + gap), cy, cw, 74, "内存页", &n(used as u64), "4 KiB / 页", crate::theme::TEXT);
    tm_stat_card(x + 2 * (cw + gap), cy, cw, 74, "任务", &n(ntasks as u64), "进程 / 线程", crate::theme::OK);
    tm_stat_card(x + 3 * (cw + gap), cy, cw, 74, "CPU", &n(cpu_total as u64), "% 采样占用", crate::theme::WARN);
    *y = cy + 74;

    let bw = w.w - (x - w.x as u32) - 24;
    let my = *y + 10;
    fb::draw_text_ui(x, my, "物理内存", crate::theme::MUTED);
    let mut mr = [0u8; 40];
    let mut mk = put_nums3(&mut mr, used_mib, total_mib, b'/');
    for c in " MiB".bytes() {
        mr[mk] = c;
        mk += 1;
    }
    let mem_right = core::str::from_utf8(&mr[..mk]).unwrap_or("-");
    fb::draw_text_ui(x + bw - fb::text_len_ui(mem_right), my, mem_right, crate::theme::TEXT);
    crate::theme::bar(x, my + 20, bw, mem_pct, crate::theme::ACCENT);
    *y = my + 40;

    let ty = *y + 4;
    let cols: [(&str, u32); 7] = [
        ("PID", 8),
        ("名称", 42),
        ("状态", 166),
        ("CPU", 232),
        ("内存", 292),
        ("切换", 370),
        ("优先级", 448),
    ];
    for (label, dx) in cols.iter() {
        fb::draw_text_ui(x + dx, ty, label, crate::theme::DIM);
    }

    let row_y = ty + 22;
    let row_h = 26u32;
    if ntasks == 0 {
        fb::rounded_rect(x as i32, (row_y + 2) as i32, bw, 34, 8, 0xeef2f9);
        let mut empty_buf = [0u8; 128];
        let mut ek = 0;
        for c in "暂无用户进程；就绪 ".bytes() {
            empty_buf[ek] = c;
            ek += 1;
        }
        ek += put_num(&mut empty_buf[ek..], ready as u64);
        for c in " · 等待 ".bytes() {
            empty_buf[ek] = c;
            ek += 1;
        }
        ek += put_num(&mut empty_buf[ek..], blocked as u64);
        for c in " · 已退出 ".bytes() {
            empty_buf[ek] = c;
            ek += 1;
        }
        ek += put_num(&mut empty_buf[ek..], zombies as u64);
        let empty = core::str::from_utf8(&empty_buf[..ek]).unwrap_or("暂无用户进程");
        let ew = fb::text_len_ui(empty);
        fb::draw_text_ui(x + (bw - ew) / 2, row_y + 13, empty, crate::theme::DIM);
    }
    for i in 0..ntasks {
        let ry = row_y + i as u32 * row_h;
        if ry + 22 > w.y as u32 + w.h - 58 {
            break;
        }
        fb::rounded_rect(x as i32, ry as i32, bw, 22, 6, if i % 2 == 0 { 0xeef2f9 } else { 0x171a1f });
        let t = &tasks[i];
        fb::draw_text_ui(x + 8, ry + 5, &n(t.id as u64), crate::theme::MUTED);
        fb::draw_text_ui(x + 42, ry + 5, tm_task_name(t), crate::theme::TEXT);
        let state_color = match t.state {
            0 => crate::theme::OK,
            1 => crate::theme::WARN,
            2 => 0xd0342f,
            _ => crate::theme::DIM,
        };
        crate::theme::tag((x + 166) as i32, (ry + 2) as i32, crate::sched::state_name(t.state), state_color);
        fb::draw_text_ui(x + 232, ry + 5, &n(unsafe { TM_CPU_PCT[i] } as u64), crate::theme::TEXT);
        if t.thread {
            fb::draw_text_ui(x + 292, ry + 5, "共享", crate::theme::MUTED);
        } else {
            let mut mb = [0u8; 24];
            let mn = put_num(&mut mb, t.mem_kb as u64);
            let mem_s = core::str::from_utf8(&mb[..mn]).unwrap_or("0");
            fb::draw_text_ui(x + 292, ry + 5, mem_s, crate::theme::TEXT);
            fb::draw_text_ui(x + 292 + fb::text_len_ui(mem_s) + 4, ry + 5, "KiB", crate::theme::DIM);
        }
        fb::draw_text_ui(x + 370, ry + 5, &n(t.switches as u64), crate::theme::MUTED);
        fb::draw_text_ui(x + 448, ry + 5, &n(t.prio as u64), crate::theme::MUTED);
    }
    let shown_rows = ntasks.max(6);
    *y = row_y + shown_rows as u32 * row_h + 8;

    let mut files = 0u64;
    let mut kb = 0u64;
    let mut apps = 0u64;
    let _ = crate::afs::list(&mut |name: &str, _i, typ, size, _m, _u| {
        if typ != 1 {
            return;
        }
        files += 1;
        kb += (size as u64 + 1023) / 1024;
        if name.ends_with(".asp") {
            apps += 1;
        }
    });
    let mut fb_buf = [0u8; 40];
    let mut fk = put_num(&mut fb_buf, files);
    for c in " 个 · ".bytes() {
        fb_buf[fk] = c;
        fk += 1;
    }
    fk += put_num(&mut fb_buf[fk..], kb);
    for c in " KiB".bytes() {
        fb_buf[fk] = c;
        fk += 1;
    }
    let f_s = core::str::from_utf8(&fb_buf[..fk]).unwrap_or("-");
    let mut ab = [0u8; 16];
    let an = put_num(&mut ab, apps);
    let a_s = core::str::from_utf8(&ab[..an]).unwrap_or("0");

    kv(x, *y, "AFS 文件", f_s, 0x1b2432);
    *y += 24;
    kv(x, *y, "应用包", a_s, 0x1b2432);
    *y += 24;
    kv(x, *y, "内核版本", crate::update::CURRENT_VER, 0x1b2432);
    *y += 24;
    fb::draw_text_ui(x, *y, "列表每 0.5 秒刷新；线程共享主进程内存", 0x7a8698);
}

/// P5-6e：包管理页 —— 三个数字卡 + 胶囊 tab + 分类 chips + 卡片行
static mut PG_TAB: usize = 0; // 0 全部 / 1 已装
static mut PG_CAT: usize = 99; // 99 = 不限
static mut PG_TOP: usize = 0;
static mut PG_SEL: usize = 0;
static mut PG_MSG: &'static str = "";
static mut PG_ROWS_PER: usize = 10; // 与 draw_pkg 的 PG_ROWS 一致

const PG_ROWS: usize = 10;
const PG_ROWH: i32 = 27;

/// 分类 chips 的短名（与 pkgidx::CATS 的顺序一一对应）
const CAT_SHORT: [&str; 12] = ["语言", "构建", "版本", "网络", "编辑", "系统", "数据", "媒体", "安全", "库", "安卓", "应用"];

fn pg_cat_name() -> &'static str {
    unsafe {
        if PG_CAT == 99 {
            "全部"
        } else {
            CAT_SHORT[PG_CAT.min(CAT_SHORT.len() - 1)]
        }
    }
}

fn pkg_cat_short(cat: &str) -> &'static str {
    for (i, (key, _)) in crate::pkgidx::CATS.iter().enumerate() {
        if *key == cat {
            return CAT_SHORT[i.min(CAT_SHORT.len() - 1)];
        }
    }
    "其他"
}

fn num_s(n: usize) -> ([u8; 8], usize) {
    let mut b = [b'0'; 8];
    let mut d = 1usize;
    let mut v = n;
    while v >= 10 {
        v /= 10;
        d += 1;
    }
    let mut i = d;
    let mut v = n;
    while i > 0 {
        i -= 1;
        b[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    (b, d)
}

fn pkg_size_text(n: usize, out: &mut [u8; 16]) -> &str {
    let (b, d) = num_s(n);
    let mut k = 0;
    for i in 0..d {
        out[k] = b[i];
        k += 1;
    }
    if n < 1024 {
        out[k] = b' ';
        out[k + 1] = b'B';
        k += 2;
    } else {
        out[k] = b'K';
        out[k + 1] = b'B';
        k += 2;
    }
    core::str::from_utf8(&out[..k]).unwrap_or("?")
}

fn draw_pkg(w: fb::Win, x: u32, y: &mut u32) {
    let (total, on) = crate::shell::pkg_stats();
    let hits = crate::shell::pkg_hits(unsafe { PG_CAT }, unsafe { PG_TAB == 1 });
    let y0 = crate::theme::section(x, w.y as u32 + 56, "软件包", "点一下真落盘，不是摆设");
    let _ = y;

    // 三个数字卡
    let cy = y0 as i32 - 4;
    let cw = 168u32;
    let items: [(&str, usize, u32); 3] = [("索引", total, crate::theme::TEXT), ("已装", on, crate::theme::OK), ("命中", hits, crate::theme::ACCENT)];
    for (i, (lab, v, c)) in items.iter().enumerate() {
        let cx = x as i32 + i as i32 * (cw as i32 + 12);
        crate::theme::card(cx, cy, cw, 56);
        let (b, d) = num_s(*v);
        let s = core::str::from_utf8(&b[..d]).unwrap_or("0");
        fb::draw_text(cx as u32 + 14, cy as u32 + 5, s, *c, 2);
        fb::draw_text_ui(cx as u32 + 14, cy as u32 + 38, lab, crate::theme::DIM);
    }

    // tab + 翻页
    let ty = cy + 66;
    let t1 = unsafe { PG_TAB == 0 };
    crate::theme::chip(x as i32, ty, 68, 28, "全部", t1);
    crate::theme::chip(x as i32 + 76, ty, 68, 28, "已装", !t1);
    let rx = (x + 528 - 68) as i32;
    fb::rounded_rect(rx, ty, 32, 28, 14, crate::theme::CARD);
    fb::draw_text_ui((rx + 12) as u32, (ty + 6) as u32, "↑", crate::theme::MUTED);
    fb::rounded_rect(rx + 38, ty, 32, 28, 14, crate::theme::CARD);
    fb::draw_text_ui((rx + 50) as u32, (ty + 6) as u32, "↓", crate::theme::MUTED);
    // 页码
    let page = unsafe { PG_TOP } / PG_ROWS + 1;
    let pages = (hits + PG_ROWS - 1) / PG_ROWS;
    let mut pb = [0u8; 16];
    let mut k = 0;
    let (b1, d1) = num_s(page);
    for i in 0..d1 { pb[k] = b1[i]; k += 1 }
    pb[k] = b'/'; k += 1;
    let (b2, d2) = num_s(pages.max(1));
    for i in 0..d2 { pb[k] = b2[i]; k += 1 }
    let ps = core::str::from_utf8(&pb[..k]).unwrap_or("1/1");
    fb::draw_text_ui((rx - 52) as u32, (ty + 6) as u32, ps, crate::theme::DIM);

    // 分类 chips：一行 13 个（全部 + 12 类）
    let qy = ty + 34;
    let qw = 38u32;
    let gap = 2i32;
    for i in 0..13 {
        let qx = x as i32 + i as i32 * (qw as i32 + gap);
        let lab = if i == 0 { "全部" } else { CAT_SHORT[i - 1] };
        let sel = unsafe { if i == 0 { PG_CAT == 99 } else { PG_CAT == i - 1 } };
        crate::theme::chip(qx, qy, qw, 26, lab, sel);
    }

    // 列表
    let ly = qy + 50;
    let lw = 528u32;
    fb::draw_text_ui(x + 22, (ly - 16) as u32, "名称", crate::theme::DIM);
    fb::draw_text_ui(x + 150, (ly - 16) as u32, "版本", crate::theme::DIM);
    fb::draw_text_ui(x + 238, (ly - 16) as u32, "分类", crate::theme::DIM);
    fb::draw_text_ui(x + 310, (ly - 16) as u32, "大小", crate::theme::DIM);
    fb::draw_text_ui(x + 480, (ly - 16) as u32, "状态", crate::theme::DIM);
    let cat = unsafe { PG_CAT };
    let only = unsafe { PG_TAB == 1 };
    let top = unsafe { PG_TOP };
    let sel = unsafe { PG_SEL };
    for r in 0..PG_ROWS {
        let ry = ly + r as i32 * PG_ROWH;
        let idx = match crate::shell::pkg_nth(cat, only, top + r) {
            Some(i) => i,
            None => break,
        };
        let p = &crate::pkgidx::PKGS[idx];
        let on_i = crate::shell::pkg_on(idx);
        if r == sel {
            fb::rounded_rect(x as i32 - 4, ry - 1, lw + 8, (PG_ROWH - 3) as u32, 8, crate::theme::CARD_SEL);
        } else if r % 2 == 1 {
            fb::rounded_rect(x as i32 - 4, ry - 1, lw + 8, (PG_ROWH - 3) as u32, 8, 0xe7edf5);
        }
        fb::circle((x + 8) as i32, ry + 10, 4, if on_i { crate::theme::OK } else { 0xcfd9e6 }, 255);
        fb::draw_text_ui(x + 22, (ry + 3) as u32, p.name, if on_i { crate::theme::TEXT } else { crate::theme::SUB });
        fb::draw_text_ui(x + 150, (ry + 3) as u32, p.ver, crate::theme::DIM);
        fb::draw_text_ui(x + 238, (ry + 3) as u32, pkg_cat_short(&p.cat), crate::theme::MUTED);
        let mut size_buf = [0u8; 16];
        let size_s = pkg_size_text(p.blob.len(), &mut size_buf);
        fb::draw_text_ui(x + 310, (ry + 3) as u32, size_s, crate::theme::MUTED);
        crate::theme::tag(
            (x + lw - 48) as i32,
            ry + 4,
            if on_i { "已装" } else { "可装" },
            if on_i { crate::theme::OK } else { crate::theme::DIM },
        );
    }

    // 底部
    let by = (w.y + 510) as u32;
    fb::draw_text_ui(x, by, "点行装/卸 · ↑↓翻页 · 点分类换组 · 应用类带 ELF", crate::theme::DIM);
    let msg = unsafe { PG_MSG };
    if !msg.is_empty() {
        fb::draw_text_ui(x, by + 18, brief(msg, 40), crate::theme::OK);
    }
}

/// 包页命中
fn pkg_click(x: i32, y: i32, w: fb::Win) {
    let cx = w.x + NAV_X + NAV_W + 18;
    let ty = w.y + 82 + 66; // 与 draw 里一致：section 返回 w.y+86，卡片再上移 4px
    if y >= ty && y <= ty + 28 {
        if x >= cx && x <= cx + 68 {
            unsafe { PG_TAB = 0; PG_TOP = 0; PG_SEL = 0; PG_MSG = "" };
            return;
        }
        if x >= cx + 76 && x <= cx + 144 {
            unsafe { PG_TAB = 1; PG_TOP = 0; PG_SEL = 0; PG_MSG = "" };
            return;
        }
        let rx = cx + 528 - 68;
        if x >= rx && x <= rx + 32 {
            unsafe { PG_TOP = PG_TOP.saturating_sub(PG_ROWS) };
            return;
        }
        if x >= rx + 38 && x <= rx + 70 {
            let hits = crate::shell::pkg_hits(unsafe { PG_CAT }, unsafe { PG_TAB == 1 });
            let max_top = hits.saturating_sub(PG_ROWS);
            unsafe { PG_TOP = (PG_TOP + PG_ROWS).min(max_top) };
            return;
        }
        return;
    }
    // 分类 chips
    let qy = ty + 34;
    if y >= qy && y <= qy + 26 {
        let qw = 40;
        for i in 0..12 {
            let qx = cx + i * (qw + 2);
            if x >= qx && x <= qx + qw {
                unsafe {
                    PG_CAT = if i == 0 { 99 } else { (i - 1) as usize };
                    PG_TOP = 0;
                    PG_SEL = 0;
                    PG_MSG = "";
                }
                return;
            }
        }
        return;
    }
    // 行
    let ly = qy + 50;
    if y >= ly && y < ly + (PG_ROWS as i32) * PG_ROWH {
        let r = ((y - ly) / PG_ROWH) as usize;
        let idx = match crate::shell::pkg_nth(unsafe { PG_CAT }, unsafe { PG_TAB == 1 }, unsafe { PG_TOP } + r) {
            Some(i) => i,
            None => return,
        };
        unsafe { PG_SEL = r };
        match crate::shell::pkg_toggle(idx) {
            Ok(true) => unsafe { PG_MSG = "已装入 · 占位包已落盘" },
            Ok(false) => unsafe { PG_MSG = "已卸载 · 文件保留" },
            Err(_) => unsafe { PG_MSG = "写盘失败 · 先 fmt+mkfs" },
        }
    }
}

// ── 格式页（P5-6e）────────────────────────────────────────────
fn brief(s: &'static str, max: usize) -> &'static str {
    // 静态字符串按字符截断（不切坏 UTF-8）
    let mut n = 0;
    for (i, _) in s.char_indices() {
        n += 1;
        if n > max {
            return &s[..i];
        }
    }
    s
}

/// 格式页分两页：第 0 页 = 组 0..3，第 1 页 = 组 3..5
static mut FM_PAGE: usize = 0;
static mut FM_GRP: usize = 99; // 99 = 全部，0..4 = 只看一组（点 chips）
static mut FM_SEL: usize = 0;

fn fm_groups(pg: usize) -> (usize, usize) {
    if pg == 0 {
        (0, 3)
    } else {
        (3, 5)
    }
}

fn draw_formats(w: fb::Win, x: u32, y: &mut u32) {
    use crate::formats::{gcount, gnth, FMT, GRP};
    let y0 = crate::theme::section(x, w.y as u32 + 56, "格式清单", "");
    let _ = y;
    let tw = 528u32;
    // 翻页按钮（标题行右侧）
    let pg = unsafe { FM_PAGE };
    let grp0 = unsafe { FM_GRP };
    let rx = (x + tw - 66) as i32;
    fb::rounded_rect(rx, w.y + 54, 30, 24, 12, crate::theme::CARD);
    fb::draw_text_ui((rx + 11) as u32, (w.y + 58) as u32, "↑", if pg == 0 { 0xc7d2e1 } else { crate::theme::MUTED });
    fb::rounded_rect(rx + 34, w.y + 54, 30, 24, 12, crate::theme::CARD);
    fb::draw_text_ui((rx + 45) as u32, (w.y + 58) as u32, "↓", if pg == 1 { 0xc7d2e1 } else { crate::theme::MUTED });

    // 分组 chips：全部 + 5 组（点一下只看这组）
    let qy = y0 as i32 + 4;
    let qw = 84u32;
    for i in 0..6 {
        let qx = x as i32 + i as i32 * (qw as i32 + 4);
        let grp_s = ["磁盘", "执行", "应用", "图形", "文本"];
        let lab = if i == 0 { "全部" } else { grp_s[i - 1] };
        let sel = unsafe { if i == 0 { FM_GRP == 99 } else { FM_GRP == i - 1 } };
        crate::theme::chip(qx, qy, qw, 26, lab, sel);
    }
    let mut yy = y0 + 34;
    let grp = unsafe { FM_GRP };
    let (g0, g1) = if grp != 99 { (grp, grp + 1) } else { fm_groups(pg) };
    for g in g0..g1 {
        fb::draw_text_ui(x, yy, GRP[g], crate::theme::ACCENT);
        let cs = n(gcount(g as u8) as u64);
        fb::draw_text_ui((x + tw - 44) as u32, yy, cs, crate::theme::DIM);
        fb::draw_text_ui((x + tw - 28) as u32, yy, "种", crate::theme::DIM);
        yy += 18;
        for j in 0..gcount(g as u8) {
            if let Some(ix) = gnth(g as u8, j) {
                let f = &FMT[ix];
                if unsafe { FM_SEL } == ix {
                    fb::rounded_rect(x as i32 - 6, yy as i32 - 2, tw + 12, 18, 6, crate::theme::CARD_SEL);
                }
                fb::circle((x + 6) as i32, (yy + 6) as i32, 3, crate::theme::ACCENT, 200);
                fb::draw_text_ui(x + 16, yy, f.name, crate::theme::TEXT);
                fb::draw_text_ui(x + 232, yy, f.cmd, crate::theme::DIM);
                yy += 18;
            }
        }
        yy += 4;
    }
    if grp0 == 99 && pg == 0 {
        fb::draw_text_ui(x, (w.y + 430) as u32, "第 2 页还有 图形与文档 / 文本与压缩 共 9 种 ↓", crate::theme::DIM);
    }
    // 底部两行详情
    let sel = unsafe { FM_SEL };
    let f = &FMT[sel];
    let by = (w.y + 500) as u32;
    fb::fill_rect(x, by - 8, tw, 1, crate::theme::LINE);
    fb::draw_text_ui(x, by, "魔数", crate::theme::DIM);
    fb::draw_text_ui(x + 44, by, brief(f.magic, 28), crate::theme::MUTED);
    fb::draw_text_ui(x + 260, by, brief(f.cmd, 20), crate::theme::MUTED);
    fb::draw_text_ui(x, by + 18, brief(f.note, 46), crate::theme::SUB);
}

fn fmt_click(x: i32, y: i32, w: fb::Win) {
    use crate::formats::{gcount, gnth};
    let tw = 528i32;
    let cx = (w.x + NAV_X + NAV_W + 18) as i32;
    // 分组 chips
    let qy = w.y + 56 + 34 + 4;
    if y >= qy && y <= qy + 26 {
        let qw = 84;
        for i in 0..6 {
            let qx = cx + i * (qw + 4);
            if x >= qx && x <= qx + qw {
                unsafe {
                    FM_GRP = if i == 0 { 99 } else { (i - 1) as usize };
                    FM_PAGE = 0;
                    if FM_GRP != 99 {
                        FM_SEL = gnth(FM_GRP as u8, 0).unwrap_or(0);
                    }
                }
                return;
            }
        }
        return;
    }
    let rx = cx + tw - 66;
    if y >= w.y + 54 && y <= w.y + 78 {
        if x >= rx && x <= rx + 30 {
            unsafe {
                FM_PAGE = 0;
                FM_SEL = crate::formats::gnth(0, 0).unwrap_or(0);
            }
            return;
        }
        if x >= rx + 34 && x <= rx + 64 {
            unsafe {
                FM_PAGE = 1;
                FM_SEL = crate::formats::gnth(3, 0).unwrap_or(0);
            }
            return;
        }
    }
    let start = (w.y + 56 + 34 + 30) as i32;
    let mut yy = start;
    let pg = unsafe { FM_PAGE };
    let grp = unsafe { FM_GRP };
    let (g0, g1) = if grp != 99 { (grp, grp + 1) } else { fm_groups(pg) };
    for g in g0..g1 {
        yy += 18;
        for j in 0..gcount(g as u8) {
            if let Some(ix) = gnth(g as u8, j) {
                if y >= yy && y < yy + 18 {
                    unsafe { FM_SEL = ix };
                    return;
                }
                yy += 18;
            }
        }
        yy += 4;
    }
}

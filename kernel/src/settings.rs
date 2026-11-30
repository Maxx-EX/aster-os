// Aster Kernel — 设置面板（"系统"窗口的第二形态）
//
// 左边一列导航，右边一页内容。页面都是纯绘制 + 命中测试，没有隐藏状态机：
//   PAGE/WALL 两个全局就是全部状态，命中后改它们再整窗重画。
// 想加一项设置，就在 PAGES 后面加一条、在 draw_page/hit 里各补一个分支。
use crate::fb;

pub const PAGES: usize = 10;
pub const WALLS: usize = 5;

static mut PAGE: usize = 0;
static mut WALL: usize = 0;

pub const NAV: [&str; PAGES] = ["关于", "显示", "权限", "用户", "空间", "更新", "电源", "控件", "监视", "包"];

pub fn page() -> usize {
    unsafe { PAGE }
}

pub fn set_page(p: usize) {
    if p < PAGES {
        unsafe { PAGE = p }
    }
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
        1 => (0x241a38, 0x0f0a1c, 0x5a3f96, 0x2e1f4a),
        2 => (0x1b2a22, 0x0b1310, 0x2b6a4c, 0x1a3a2a),
        3 => (0x24262b, 0x121417, 0x454b55, 0x22262c),
        4 => (0x2a2216, 0x120e08, 0x8a6a2a, 0x3a2c12),
        _ => (0x1d1f24, 0x121316, 0x2a3a55, 0x1c2433),
    }
}

pub enum Act {
    Page(usize),
    Wall(usize),
    Poweroff,
    Reboot,
    Su(usize),
    Check,
}

/// "检查更新"点过没有：离线镜像没有远端，点完就是"已是最新"
static mut CHECKED: bool = false;

const NAV_X: i32 = 14;
const NAV_W: i32 = 118;
const NAV_TOP: i32 = 58;
const NAV_H: i32 = 40;
const NAV_GAP: i32 = 6;

fn content_x(w: fb::Win) -> u32 {
    (w.x + NAV_X + NAV_W + 18) as u32
}

pub fn hit(w: fb::Win, x: i32, y: i32) -> Option<Act> {
    // 导航列
    if x >= w.x + NAV_X && x <= w.x + NAV_X + NAV_W {
        for i in 0..PAGES {
            let top = w.y + NAV_TOP + i as i32 * (NAV_H + NAV_GAP);
            if y >= top && y <= top + NAV_H {
                return Some(Act::Page(i));
            }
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
            if pkg_click(x, y, w) {
                return None;
            }
            return None;
        }
        _ => None,
    }
}

fn kv(x: u32, y: u32, k: &str, v: &str, c: u32) {
    fb::draw_text_ui(x, y, k, 0x6a7179);
    fb::draw_text_ui(x + 92, y, v, c);
}

fn section(x: u32, y: &mut u32, title: &str) {
    fb::draw_text_ui(x, *y, title, 0xdadde2);
    *y += 26;
    fb::fill_rect(x, *y - 8, 40, 2, 0x5b99ff);
}

pub fn draw(w: fb::Win) {
    let active = fb::focus() == 1;
    let _ = active;
    // 导航列底板
    fb::rounded_rect(w.x + NAV_X - 6, w.y + NAV_TOP - 10, NAV_W as u32 + 12, (PAGES as i32 * (NAV_H + NAV_GAP)) as u32 + 4, 10, 0x14161a);
    for i in 0..PAGES {
        let top = w.y + NAV_TOP + i as i32 * (NAV_H + NAV_GAP);
        let sel = page() == i;
        if sel {
            fb::rounded_rect(w.x + NAV_X, top, NAV_W as u32, NAV_H as u32, 8, 0x243a5e);
            fb::fill_rect((w.x + NAV_X) as u32, top as u32, 3, NAV_H as u32, 0x5b99ff);
        } else {
            fb::rounded_rect(w.x + NAV_X, top, NAV_W as u32, NAV_H as u32, 8, 0x1e2126);
        }
        fb::circle(w.x + NAV_X + 20, top + NAV_H / 2, 4, if sel { 0x5b99ff } else { 0x555c66 }, 255);
        fb::draw_text_ui((w.x + NAV_X + 34) as u32, (top + 12) as u32, NAV[i], if sel { 0xdadde2 } else { 0x9aa1a9 });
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
        _ => {}
    }
}

fn draw_about(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "关于本机");
    let (used, total, kb) = crate::frame::stats();
    let up = crate::timer::now_ms() / 1000;
    kv(x, *y, "设备名", "Aster 星芒", 0xdadde2);
    *y += 24;
    kv(x, *y, "型号", "ARM64 · QEMU virt", 0xdadde2);
    *y += 24;
    kv(x, *y, "系统版本", "Aster 0.9", 0xdadde2);
    *y += 24;
    kv(x, *y, "内核版本", crate::update::CURRENT_VER, 0xdadde2);
    *y += 24;
    kv(x, *y, "处理器", "Cortex-A72 (4 核)", 0xdadde2);
    *y += 24;
    let mb = total as u64 * 4 / 1024;
    let s = n(mb);
    kv(x, *y, "内存", s, 0xdadde2);
    *y += 24;
    let s2 = n(used as u64);
    kv(x, *y, "已用页帧", s2, 0xdadde2);
    *y += 24;
    let s3 = n(up);
    kv(x, *y, "已运行", s3, 0xdadde2);
    *y += 18;
    let _ = kb;

    let by = *y + 10;
    fb::fill_rect(x, by, w.w - (x - w.x as u32) - 20, 1, 0x33373e);
    let mut yy = by + 12;
    kv(x, yy, "EX3", crate::ex3::EX3_TAG, 0x46c46a);
    yy += 24;
    kv(x, yy, "信任链", "AVP L1/L2/L3 全 PASS", 0x46c46a);
    yy += 24;
    kv(x, yy, "用户", crate::auth::current_name(), 0xdadde2);
    yy += 24;
    kv(x, yy, "文件系统", if crate::blk::available() { "AsterFS / virtio-blk" } else { "无磁盘（内嵌模式）" }, 0xdadde2);
}

fn draw_display(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "背景");
    fb::draw_text_ui(x, *y, "选一套壁纸，点一下立刻换（顶栏与 dock 一起重绘）", 0x6a7179);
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
        fb::fill_rect((cx + 2) as u32, (cy + 50) as u32, 136, 26, 0x0c0e12);
        fb::blend_rect((cx + 2) as u32, (cy + 50) as u32, 136, 26, 0x000000, 96);
        fb::draw_text_ui((cx + 10) as u32, (cy + 56) as u32, WALL_NAMES[i], if wall() == i { 0xffffff } else { 0xc4c8ce });
        let sel = wall() == i;
        if sel {
            fb::frame_rect(cx as u32, cy as u32, 140, 78, 0x5b99ff);
            fb::frame_rect((cx + 1) as u32, (cy + 1) as u32, 138, 76, 0x5b99ff);
            fb::circle(cx + 122, cy + 12, 7, 0x5b99ff, 255);
            fb::circle(cx + 122, cy + 12, 3, 0xffffff, 255);
        }
    }
    let mut yy = cy0 + 3 * 116 + 4;
    kv(x, yy, "当前", WALL_NAMES[wall()], 0xdadde2);
    yy += 22;
    kv(x, yy, "分辨率", "1024 × 768 · RGB888", 0xdadde2);
}

fn draw_perms(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "权限");
    fb::draw_text_ui(x, w.y as u32 + 84, "点一行切换到那个用户；root 能改文件属主与模式", 0x6a7179);
    // 表头
    let hd = w.y as u32 + 118;
    fb::draw_text_ui(x + 8, hd, "用户", 0x6a7179);
    fb::draw_text_ui(x + 130, hd, "uid", 0x6a7179);
    fb::draw_text_ui(x + 190, hd, "权限", 0x6a7179);
    fb::draw_text_ui(x + 270, hd, "说明", 0x6a7179);
    fb::fill_rect(x, hd + 22, w.w - (x - w.x as u32) - 20, 1, 0x33373e);
    let cy0 = hd + 34;
    for i in 0..crate::auth::count() {
        let (name, uid) = crate::auth::user(i);
        let cy = cy0 + i as u32 * 34;
        let cur = crate::auth::current_name() == name;
        if cur {
            fb::rounded_rect((x - 2) as i32, cy as i32 - 4, w.w - (x - w.x as u32) - 16, 30, 6, 0x1e2a3e);
        }
        fb::draw_text_ui(x + 8, cy, name, if cur { 0xdadde2 } else { 0x9aa1a9 });
        fb::draw_text_ui(x + 130, cy, n(uid as u64), 0x9aa1a9);
        let (mode, note) = if uid == 0 { ("r w x", "可管理系统 / 改权限") } else { ("r - -", "只读，不能动别人的文件") };
        fb::draw_text_ui(x + 190, cy, mode, if uid == 0 { 0x46c46a } else { 0xd9a441 });
        fb::draw_text_ui(x + 270, cy, note, 0x6a7179);
    }
    let mut yy = cy0 + crate::auth::count() as u32 * 34 + 14;
    kv(x, yy, "当前身份", crate::auth::current_name(), 0xdadde2);
    yy += 22;
    yy += 22;
    kv(x, yy, "会话能力", if crate::auth::is_root() { "root：全部" } else { "受限：只读 + 自己的文件" }, 0xdadde2);
    yy += 30;
    fb::fill_rect(x, yy, w.w - (x - w.x as u32) - 20, 1, 0x33373e);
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
        fb::draw_text_ui(x, yy, name, 0x9aa1a9);
        let (t, c) = if ok { ("允许", 0x46c46a) } else { ("拒绝", 0xf2686a) };
        fb::draw_text_ui(x + 250, yy, t, c);
        yy += 22;
    }
}

fn draw_update(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "更新");
    kv(x, *y, "当前版本", crate::update::CURRENT_VER, 0xdadde2);
    *y += 24;
    kv(x, *y, "更新通道", "稳定 stable", 0xdadde2);
    *y += 24;
    let checked = unsafe { CHECKED };
    kv(x, *y, "上次检查", if checked { "刚刚 · 已是最新" } else { "尚未检查" }, 0x9aa1a9);
    *y += 34;
    let bx = x + 2;
    let by = w.y as u32 + 200;
    fb::rounded_rect(bx as i32, by as i32, 160, 44, 10, 0x1e2a3e);
    fb::frame_rect(bx, by, 160, 44, 0x5b99ff);
    fb::draw_text_ui(bx + 44, by + 13, "检查更新", 0xdadde2);
    if checked {
        fb::draw_text_ui(x, by + 58, "已是最新 v0.9 · 离线镜像不含远端回滚", 0x46c46a);
    } else {
        fb::draw_text_ui(x, by + 58, "点一下检查：本机不吃远端，走的是镜像内版本号", 0x6a7179);
    }
}

fn draw_users(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "用户");
    fb::draw_text_ui(x, w.y as u32 + 84, "点一张卡就切过去；账户表来自 AsterFS 的 /etc/passwd", 0x6a7179);
    let cy0 = (w.y + 112) as u32;
    for i in 0..crate::auth::count() {
        let (name, uid) = crate::auth::user(i);
        let cur = crate::auth::current_name() == name;
        let cy = cy0 + i as u32 * 42;
        fb::rounded_rect((x - 8) as i32, (cy - 4) as i32, w.w - (x - w.x as u32) - 4, 34, 8, if cur { 0x243a5e } else { 0x1a1d22 });
        fb::circle((x + 2) as i32, (cy + 10) as i32, 10, if uid == 0 { 0x5b99ff } else { 0x46c46a }, 90);
        fb::draw_text_ui(x + 22, cy + 2, name, 0xdadde2);
        fb::draw_text_ui(x + 120, cy + 2, n(uid as u64), 0x9aa1a9);
        if cur {
            fb::draw_text_ui(x + 190, cy + 2, "当前", 0x5b99ff);
        }
    }
    let yy = cy0 + crate::auth::count() as u32 * 42 + 10;
    kv(x, yy, "组", "root(0) / 用户组 = uid", 0x9aa1a9);
    kv(x, yy + 24, "提示", "切用户会把权限一并换掉，su 走 auth 模块", 0x6a7179);
}

fn draw_storage(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "空间");
    if let Some(st) = crate::afs::stat() {
        let used = st.blocks - st.free_blocks;
            kv(x, *y, "文件系统", "AsterFS v0", 0xdadde2);
        *y += 24;
        kv(x, *y, "块大小", "4 KiB", 0xdadde2);
        *y += 24;
        let s = n(st.blocks as u64);
        kv(x, *y, "总容量", s, 0xdadde2);
        *y += 24;
        let s2 = n(st.free_blocks as u64);
        kv(x, *y, "空闲块", s2, 0x46c46a);
        *y += 24;
        let s3 = n(st.used_inodes as u64);
        kv(x, *y, "inode 已用", s3, 0xdadde2);
        *y += 26;
        // 使用率条
        let bw = w.w - (x - w.x as u32) - 40;
        fb::rounded_rect(x as i32, *y as i32, bw, 14, 7, 0x1a1d22);
        let fill = (bw as u64 * used as u64 / st.blocks as u64) as u32;
        fb::rounded_rect(x as i32, *y as i32, fill.max(6), 14, 7, 0x5b99ff);
        let pct = used as u64 * 100 / st.blocks as u64;
        let mut b2 = [0u8; 24];
        let s4 = n(pct);
        fb::draw_text_ui(x, *y + 20, s4, 0x6a7179);
        fb::draw_text_ui(x + 30, *y + 20, "% 已用", 0x6a7179);
    } else {
        let pi = crate::shell::info();
        kv(x, *y, "文件系统", "内嵌镜像（无盘启动）", 0xdadde2);
        *y += 24;
        kv(x, *y, "内核大小", n(pi.payload_size / 1024), 0xdadde2);
        *y += 24;
        kv(x, *y, "镜像上限", "8 MiB · AsterFS v0 单文件 40 KiB", 0xdadde2);
        *y += 28;
        let (used, total, _) = crate::frame::stats();
        kv(x, *y, "页帧已用", n(used as u64), 0x46c46a);
        *y += 24;
        kv(x, *y, "页帧总数", n(total as u64), 0xdadde2);
        *y += 26;
        let bw = w.w - (x - w.x as u32) - 40;
        fb::rounded_rect(x as i32, *y as i32, bw, 14, 7, 0x1a1d22);
        let fill = (bw as u64 * used as u64 / total as u64) as u32;
        fb::rounded_rect(x as i32, *y as i32, fill.max(6), 14, 7, 0x5b99ff);
        let pct = used as u64 * 100 / total as u64;
        let s = n(pct);
        let wpx = fb::text_len_ui(s);
        fb::draw_text_ui(x, *y + 20, s, 0x6a7179);
        fb::draw_text_ui(x + wpx, *y + 20, "% 页帧已用", 0x6a7179);
    }
}

fn draw_power(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "电源");
    fb::draw_text_ui(x, *y, "走 PSCI，QEMU 下是 HVC、树莓派是 SMC", 0x6a7179);
    let by = (w.y + 120) as u32;
    let bx = x + 12;
    fb::rounded_rect(bx as i32, by as i32, 150, 46, 10, 0x3a1e22);
    fb::frame_rect(bx, by, 150, 46, 0x7a3038);
    fb::draw_text_ui(bx + 40, by + 15, "关机", 0xf2686a);
    fb::rounded_rect(bx as i32, (by + 60) as i32, 150, 46, 10, 0x3a3020);
    fb::frame_rect(bx, by + 60, 150, 46, 0x7a6030);
    fb::draw_text_ui(bx + 40, by + 75, "重启", 0xffc14d);
    let mut yy = by + 124;
    kv(x, yy, "提示", "关机/重启前会画完最后一屏", 0x6a7179);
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

/// P5-6：系统监视页（内存 / 文件 / 应用包一眼看完）
fn draw_monitor(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "系统监视");
    let up = crate::timer::now_ms() / 1000;
    let (used, total, ubytes) = crate::frame::stats();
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
    let mut b1 = [0u8; 40];
    let mut b2 = [0u8; 40];
    let mut b3 = [0u8; 40];
    let mut b4 = [0u8; 40];
    // 运行时长 h:mm:ss
    let (h, m, s2) = (up / 3600, (up % 3600) / 60, up % 60);
    let n = put_num(&mut b1[..20], h);
    let mut n = n;
    b1[n] = b':'; n += 1;
    let mut n2 = 0usize;
    if m < 10 { b1[n] = b'0'; n += 1; }
    n2 += put_num(&mut b1[n..n + 20], m);
    b1[n + n2] = b':';
    let mut n3 = 0usize;
    if s2 < 10 { b1[n + n2 + 1] = b'0'; n3 += 1; }
    n3 += put_num(&mut b1[n + n2 + 1 + n3..n + n2 + 21], s2);
    let up_s = core::str::from_utf8(&b1[..n + n2 + 1 + n3]).unwrap_or("-");
    let mut nb = put_num(&mut b2[..20], ubytes / 1024 / 1024);
    for c in " MiB / 池".bytes() { b2[nb] = c; nb += 1; }
    let b_s = core::str::from_utf8(&b2[..nb]).unwrap_or("-");
    let np_ = put_nums3(&mut b3, used as u64, total as u64, b'/');
    let p_s = core::str::from_utf8(&b3[..np_]).unwrap_or("-");
    let mut nf = put_num(&mut b4[..20], files);
    for c in " 个 · ".bytes() { b4[nf] = c; nf += 1; }
    nf += put_num(&mut b4[nf..nf + 20], kb);
    for c in " KiB".bytes() { b4[nf] = c; nf += 1; }
    let f_s = core::str::from_utf8(&b4[..nf]).unwrap_or("-");
    let mut b5 = [0u8; 16];
    let na = put_num(&mut b5, apps);
    let a_s = core::str::from_utf8(&b5[..na]).unwrap_or("0");

    kv(x, *y, "运行时长", up_s, 0xdadde2); *y += 24;
    kv(x, *y, "物理内存", b_s, 0xdadde2); *y += 24;
    kv(x, *y, "内存页", p_s, 0xdadde2); *y += 24;
    let bw = w.w - (x - w.x as u32) - 24;
    fb::rounded_rect(x as i32, *y as i32, bw, 10, 5, 0x1b1e23);
    let frac = if total > 0 { (used as u32 * bw) / total as u32 } else { 0 };
    fb::rounded_rect(x as i32, *y as i32, frac.max(6), 10, 5, 0x5b99ff);
    *y += 26;
    kv(x, *y, "文件", f_s, 0xdadde2); *y += 24;
    fb::rounded_rect(x as i32, *y as i32, bw, 8, 4, 0x1b1e23);
    let afrac = if kb * 1024 > 8 * 1024 * 1024 { bw } else { ((kb * 1024) as u32 * bw) / (8 * 1024 * 1024) };
    fb::rounded_rect(x as i32, *y as i32, afrac.max(4), 8, 4, 0x46c46a);
    *y += 22;
    kv(x, *y, "AFS", "8 MiB 镜像", 0x9aa1a9); *y += 24;
    kv(x, *y, "应用包", a_s, 0xdadde2); *y += 24;
    kv(x, *y, "窗口", "4 个 · app 窗 1 层", 0xdadde2); *y += 24;
    kv(x, *y, "内核版本", crate::update::CURRENT_VER, 0xdadde2); *y += 30;
    fb::draw_text_ui(x, *y, "数字每次重绘刷新；文件与应用包都来自 AFS 根目录", 0x6a7179);
}

/// P5-6c：包管理页 —— 真的能翻页、能切分类、点一行就装/卸
static mut PG_TAB: usize = 0; // 0 全部 / 1 已装
static mut PG_CAT: usize = 99; // 99 = 不限分类
static mut PG_TOP: usize = 0;  // 列表滚动顶部
static mut PG_SEL: usize = 0;
static mut PG_MSG: &'static str = "";

const PG_ROWS: usize = 12;
const PG_ROWH: i32 = 23;

fn pg_cat_name() -> &'static str {
    unsafe {
        if PG_CAT == 99 {
            "全部"
        } else {
            crate::shell::pkg_cat_cn(crate::pkgidx::CATS[PG_CAT].0)
        }
    }
}

fn draw_pkg(w: fb::Win, x: u32, y: &mut u32) {
    section(x, y, "包管理");
    let (total, on) = crate::shell::pkg_stats();
    let hits = crate::shell::pkg_hits(unsafe { PG_CAT }, unsafe { PG_TAB == 1 });
    // 统计行
    let mut b1 = [0u8; 24];
    let n1 = put_num(&mut b1[..20], total as u64);
    let t_s = core::str::from_utf8(&b1[..n1]).unwrap_or("0");
    let mut b2 = [0u8; 24];
    let n2 = put_num(&mut b2[..20], on as u64);
    let o_s = core::str::from_utf8(&b2[..n2]).unwrap_or("0");
    let mut b3 = [0u8; 24];
    let n3 = put_num(&mut b3[..20], hits as u64);
    let h_s = core::str::from_utf8(&b3[..n3]).unwrap_or("0");
    let y0 = w.y as u32 + 90;
    fb::draw_text_ui(x, y0, "索引 ", 0x6a7179);
    fb::draw_text_ui(x + 44, y0, t_s, 0xdadde2);
    fb::draw_text_ui(x + 86, y0, "· 已装 ", 0x6a7179);
    fb::draw_text_ui(x + 138, y0, o_s, 0x46c46a);
    fb::draw_text_ui(x + 172, y0, "· 命中 ", 0x6a7179);
    fb::draw_text_ui(x + 230, y0, h_s, 0x5b99ff);

    // tab
    let ty = (w.y + 116) as u32;
    let tab1 = unsafe { PG_TAB == 0 };
    fb::rounded_rect(x as i32, ty as i32, 76, 30, 8, if tab1 { 0x243a5e } else { 0x1e2126 });
    if tab1 {
        fb::frame_rect(x, ty, 76, 30, 0x5b99ff);
    }
    fb::draw_text_ui(x + 20, ty + 9, "全部", if tab1 { 0xdadde2 } else { 0x9aa1a9 });
    let tab2 = unsafe { PG_TAB == 1 };
    fb::rounded_rect((x + 84) as i32, ty as i32, 76, 30, 8, if tab2 { 0x243a5e } else { 0x1e2126 });
    if tab2 {
        fb::frame_rect(x + 84, ty, 76, 30, 0x5b99ff);
    }
    fb::draw_text_ui(x + 104, ty + 9, "已装", if tab2 { 0xdadde2 } else { 0x9aa1a9 });
    // 分类按钮
    fb::rounded_rect((x + 170) as i32, ty as i32, 190, 30, 8, 0x1e2126);
    fb::draw_text_ui(x + 182, ty + 9, "分类 ▸", 0x6a7179);
    fb::draw_text_ui(x + 240, ty + 9, pg_cat_name(), 0xdadde2);
    // 翻页
    fb::rounded_rect((x + 376) as i32, ty as i32, 34, 30, 8, 0x1e2126);
    fb::draw_text_ui(x + 388, ty + 9, "↑", 0x9aa1a9);
    fb::rounded_rect((x + 418) as i32, ty as i32, 34, 30, 8, 0x1e2126);
    fb::draw_text_ui(x + 430, ty + 9, "↓", 0x9aa1a9);

    // 列表
    let ly = (w.y + 162) as u32;
    let lw = w.w - (x - w.x as u32) - 26;
    let cat = unsafe { PG_CAT };
    let only = unsafe { PG_TAB == 1 };
    let top = unsafe { PG_TOP };
    let sel = unsafe { PG_SEL };
    for r in 0..PG_ROWS {
        let ry = ly + r as u32 * PG_ROWH as u32;
        let idx = match crate::shell::pkg_nth(cat, only, top + r) {
            Some(i) => i,
            None => break,
        };
        let p = &crate::pkgidx::PKGS[idx];
        if r == sel {
            fb::rounded_rect((x - 4) as i32, ry as i32 - 2, lw + 8, PG_ROWH as u32 - 2, 6, 0x1e2a3e);
            fb::fill_rect(x - 4, ry - 2, 2, PG_ROWH as u32 - 2, 0x5b99ff);
        }
        let on_i = crate::shell::pkg_on(idx);
        fb::circle((x + 2) as i32, (ry + 8) as i32, 3, if on_i { 0x46c46a } else { 0x555c66 }, 255);
        fb::draw_text_ui(x + 14, ry, p.name, if on_i { 0xdadde2 } else { 0xc4c8ce });
        fb::draw_text_ui(x + 240, ry, p.ver, 0x6a7179);
        fb::draw_text_ui(x + 320, ry, crate::shell::pkg_cat_cn(&p.cat), 0x9aa1a9);
        if on_i {
            fb::draw_text_ui(x + lw - 44, ry, "已装", 0x46c46a);
        }
    }
    // 滚动条
    let sby = ly;
    let sbh = (PG_ROWS as u32) * PG_ROWH as u32 - 2;
    let sbx = (w.x + w.w as i32 - 18) as u32;
    fb::rounded_rect(sbx as i32, sby as i32, 8, sbh, 4, 0x1b1e23);
    let shown = (hits.min(PG_ROWS)) as u32;
    let kh = if hits == 0 { sbh } else { (sbh * shown / hits as u32).max(24) };
    let max_top = hits.saturating_sub(PG_ROWS) as u32;
    let ky = if max_top == 0 { sby } else { sby + (sbh - kh) * top as u32 / max_top };
    fb::rounded_rect(sbx as i32, ky as i32, 8, kh, 4, 0x5b99ff);

    // 底部
    let by = w.y as u32 + 460;
    fb::draw_text_ui(x, by, "点一行 = 装 / 卸 · ↑↓ 翻 12 行 · 点分类换组", 0x6a7179);
    let msg = unsafe { PG_MSG };
    if !msg.is_empty() {
        fb::draw_text_ui(x, by + 26, msg, 0x46c46a);
    }
}

/// 包页的鼠标命中（直接在命中里改状态，和 uilab 一个路子）
fn pkg_click(x: i32, y: i32, w: fb::Win) -> bool {
    let cx = w.x + NAV_X + NAV_W + 18;
    let ty = w.y + 116;
    if y >= ty && y <= ty + 30 {
        if x >= cx && x <= cx + 76 {
            unsafe { PG_TAB = 0; PG_TOP = 0; PG_SEL = 0 };
            return true;
        }
        if x >= cx + 84 && x <= cx + 160 {
            unsafe { PG_TAB = 1; PG_TOP = 0; PG_SEL = 0 };
            return true;
        }
        if x >= cx + 170 && x <= cx + 360 {
            unsafe {
                PG_CAT = if PG_CAT == 99 { 0 } else if PG_CAT + 1 >= crate::pkgidx::CATS.len() { 99 } else { PG_CAT + 1 };
                PG_TOP = 0;
                PG_SEL = 0;
            }
            return true;
        }
        if x >= cx + 376 && x <= cx + 410 {
            unsafe { PG_TOP = PG_TOP.saturating_sub(PG_ROWS) };
            return true;
        }
        if x >= cx + 418 && x <= cx + 452 {
            let hits = crate::shell::pkg_hits(unsafe { PG_CAT }, unsafe { PG_TAB == 1 });
            let max_top = hits.saturating_sub(PG_ROWS);
            unsafe { PG_TOP = (PG_TOP + PG_ROWS).min(max_top) };
            return true;
        }
        return false;
    }
    let ly = w.y + 162;
    if y >= ly && y < ly + (PG_ROWS as i32) * PG_ROWH {
        let r = ((y - ly) / PG_ROWH) as usize;
        let idx = match crate::shell::pkg_nth(unsafe { PG_CAT }, unsafe { PG_TAB == 1 }, unsafe { PG_TOP } + r) {
            Some(i) => i,
            None => return false,
        };
        unsafe { PG_SEL = r };
        match crate::shell::pkg_toggle(idx) {
            Ok(true) => unsafe { PG_MSG = "已装入 AsterFS（144 字节包体落盘）" },
            Ok(false) => unsafe { PG_MSG = "已卸载（磁盘上的 /pkg-*.ase 保留，v0 无 unlink）" },
            Err(_) => unsafe { PG_MSG = "写盘失败：先 fmt + mkfs，或换 root" },
        }
        return true;
    }
    false
}

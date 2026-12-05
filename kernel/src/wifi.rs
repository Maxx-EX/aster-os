// Aster Kernel — 无线局域网桌面状态机
//
// 现实边界：QEMU virt 没有 802.11 设备；树莓派 BCM43438 挂在 SDIO 上，
// 完整真机链路仍需要 SDHCI → SDIO → 固件上传 → WPA2 四步握手。
// 因此本模块先把桌面交互做完整：搜索、热点列表、密码输入、连接状态和错误反馈。
// 没有真实驱动时只显示诚实的“无硬件/驱动未完成”，绝不把空扫描伪装成热点。
#![allow(dead_code, static_mut_refs)]

use crate::fb;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backend {
    /// 没有可用无线硬件：不假装有
    None,
    /// SDIO 上的 BCM43438（树莓派）
    SdioBrcm,
}

#[derive(Clone, Copy)]
pub struct WifiStatus {
    pub backend: Backend,
    /// SDHCI 控制器是否在线
    pub sdio_host: bool,
    /// SDIO 卡是否应答 CMD5
    pub sdio_card: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sec {
    Open,
    Wpa2,
    Wpa3,
    Unknown,
}

impl Sec {
    fn label(self) -> &'static str {
        match self {
            Sec::Open => "开放",
            Sec::Wpa2 => "WPA2",
            Sec::Wpa3 => "WPA3",
            Sec::Unknown => "加密",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Ap {
    ssid: [u8; 32],
    len: u8,
    rssi: i16,
    sec: Sec,
}

impl Ap {
    fn ssid(&self) -> &str {
        let n = (self.len as usize).min(self.ssid.len());
        core::str::from_utf8(&self.ssid[..n]).unwrap_or("?")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Scanning,
    Ready,
    Connecting,
    Connected,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Scan,
    Select(usize),
    EditPwd,
    TogglePwd,
    Connect,
    Cancel,
    Disconnect,
}

const AP_MAX: usize = 12;
const PWD_MAX: usize = 32;

static mut APS: [Ap; AP_MAX] = [Ap {
    ssid: [0; 32],
    len: 0,
    rssi: 0,
    sec: Sec::Unknown,
}; AP_MAX];
static mut AP_N: usize = 0;
static mut SEL: i8 = -1;
static mut STATE: State = State::Idle;
static mut EDITING: bool = false;
static mut PWD: [u8; PWD_MAX] = [0; PWD_MAX];
static mut PWD_LEN: usize = 0;
static mut SHOW_PWD: bool = false;
static mut MSG: [u8; 96] = [0; 96];
static mut MSG_LEN: usize = 0;
static mut DEMO: bool = false;

pub fn probe() -> WifiStatus {
    let host = crate::sdhci::probe();
    match host {
        Some((b, _)) => {
            let card = crate::sdhci::sdio_probe(b);
            WifiStatus {
                backend: if card { Backend::SdioBrcm } else { Backend::None },
                sdio_host: true,
                sdio_card: card,
            }
        }
        None => WifiStatus {
            backend: Backend::None,
            sdio_host: false,
            sdio_card: false,
        },
    }
}

pub fn backend_name(b: Backend) -> &'static str {
    match b {
        Backend::None => "无 802.11 适配器",
        Backend::SdioBrcm => "BCM43438（SDIO）",
    }
}

pub fn phase() -> u8 {
    0
}

pub fn phase_text(p: u8) -> &'static str {
    match p {
        0 => "未开始：SDHCI → SDIO → 固件 → WPA2",
        1 => "SDIO 枚举完成",
        2 => "固件已上传",
        3 => "WPA2 握手完成",
        _ => "已联网",
    }
}

fn phase_short(p: u8) -> &'static str {
    match p {
        0 => "未开始",
        1 => "SDIO 枚举",
        2 => "固件上传",
        3 => "WPA2 握手",
        _ => "已联网",
    }
}

pub fn state_text() -> &'static str {
    unsafe {
        match STATE {
            State::Idle => "未扫描",
            State::Scanning => "搜索中",
            State::Ready => "待连接",
            State::Connecting => "连接中",
            State::Connected => "已连接",
            State::Failed => "连接失败",
        }
    }
}

pub fn editing() -> bool {
    unsafe { EDITING }
}

fn set_msg(s: &str) {
    let b = s.as_bytes();
    let cap = unsafe { MSG.len() };
    let n = b.len().min(cap);
    unsafe {
        MSG[..n].copy_from_slice(&b[..n]);
        MSG_LEN = n;
    }
}

fn msg() -> &'static str {
    unsafe { core::str::from_utf8(&MSG[..MSG_LEN]).unwrap_or("") }
}

fn clear_aps() {
    unsafe {
        AP_N = 0;
        for a in APS.iter_mut() {
            *a = Ap {
                ssid: [0; 32],
                len: 0,
                rssi: 0,
                sec: Sec::Unknown,
            };
        }
    }
}

fn add_ap(ssid: &str, rssi: i16, sec: Sec) {
    unsafe {
        if AP_N >= AP_MAX {
            return;
        }
        let b = ssid.as_bytes();
        let n = b.len().min(32);
        APS[AP_N].ssid[..n].copy_from_slice(&b[..n]);
        APS[AP_N].len = n as u8;
        APS[AP_N].rssi = rssi;
        APS[AP_N].sec = sec;
        AP_N += 1;
    }
}

fn load_demo() {
    clear_aps();
    add_ap("Aster-Office", -42, Sec::Wpa2);
    add_ap("XingYu-5G", -57, Sec::Wpa3);
    add_ap("Free-WiFi", -68, Sec::Open);
    add_ap("RaspberryPi", -63, Sec::Wpa2);
    add_ap("Starlight", -76, Sec::Wpa2);
    add_ap("Aster-Lab", -81, Sec::Wpa2);
}

/// 扫描入口。真实硬件驱动未完成时返回 0；`wifi demo` 只用于界面验收。
pub fn scan_aps() -> usize {
    clear_aps();
    unsafe {
        if DEMO {
            load_demo();
            STATE = State::Ready;
            set_msg("演示数据：仅验证界面，不是真实热点");
            return AP_N;
        }
    }

    let st = probe();
    match st.backend {
        Backend::None => {
            unsafe { STATE = State::Ready };
            set_msg("未检测到无线硬件；当前环境可用 virtio-net 有线网络");
        }
        Backend::SdioBrcm => {
            unsafe { STATE = State::Ready };
            set_msg("SDIO 已应答，但固件与 WPA2 驱动尚未完成");
        }
    }
    0
}

pub fn start_scan() {
    unsafe {
        STATE = State::Scanning;
        SEL = -1;
        EDITING = false;
        PWD_LEN = 0;
        SHOW_PWD = false;
    }
    set_msg("正在搜索附近无线网络…");
    scan_aps();
}

pub fn enable_demo() {
    unsafe { DEMO = true };
    start_scan();
}

pub fn select(i: usize) {
    if i >= unsafe { AP_N } {
        return;
    }
    let sec = unsafe { APS[i].sec };
    unsafe {
        SEL = i as i8;
        PWD_LEN = 0;
        SHOW_PWD = false;
        STATE = State::Ready;
        EDITING = sec != Sec::Open;
    }
    if sec == Sec::Open {
        set_msg("开放网络，无需密码");
    } else {
        set_msg("输入密码后连接");
    }
}

pub fn begin_password() {
    let i = unsafe { SEL };
    if i < 0 {
        return;
    }
    if unsafe { APS[i as usize].sec } != Sec::Open {
        unsafe { EDITING = true };
    }
}

pub fn key(c: u8) {
    if !unsafe { EDITING } {
        return;
    }
    match c {
        b'\r' | b'\n' => connect(),
        0x7f | 0x08 => {
            if unsafe { PWD_LEN } > 0 {
                unsafe { PWD_LEN -= 1 };
            }
        }
        0x20..=0x7e => {
            if unsafe { PWD_LEN } < PWD_MAX {
                unsafe {
                    PWD[PWD_LEN] = c;
                    PWD_LEN += 1;
                }
            }
        }
        _ => {}
    }
}

pub fn toggle_show() {
    unsafe { SHOW_PWD = !SHOW_PWD };
}

pub fn connect() {
    let i = unsafe { SEL };
    if i < 0 {
        set_msg("请先选择一个热点");
        unsafe { STATE = State::Failed };
        return;
    }
    let ap = unsafe { APS[i as usize] };
    if ap.sec != Sec::Open && unsafe { PWD_LEN } < 8 {
        unsafe { STATE = State::Failed };
        set_msg("WPA2/WPA3 密码至少 8 位");
        return;
    }

    unsafe {
        EDITING = false;
        STATE = State::Connecting;
    }

    if unsafe { DEMO } {
        unsafe { STATE = State::Connected };
        set_msg("演示连接成功：仅界面状态，未真实联网");
        return;
    }

    let st = probe();
    match st.backend {
        Backend::None => {
            unsafe { STATE = State::Failed };
            set_msg("没有无线硬件，无法发起连接");
        }
        Backend::SdioBrcm => {
            unsafe { STATE = State::Failed };
            set_msg("SDIO 固件/WPA2 握手未完成，暂不能连接");
        }
    }
}

pub fn cancel() {
    unsafe {
        SEL = -1;
        EDITING = false;
        PWD_LEN = 0;
        SHOW_PWD = false;
        STATE = State::Idle;
    }
    set_msg("");
}

pub fn disconnect() {
    unsafe {
        STATE = State::Ready;
        EDITING = false;
    }
    set_msg("已断开无线连接");
}

// ---------------- 桌面绘制 ----------------

fn content_x(w: fb::Win) -> i32 {
    w.x + 18
}

fn content_y(w: fb::Win) -> i32 {
    w.y + 58
}

fn right_x(w: fb::Win) -> i32 {
    w.x + 472
}

fn right_w(w: fb::Win) -> u32 {
    (w.w as i32 - 490).max(220) as u32
}

fn list_y(w: fb::Win) -> i32 {
    content_y(w) + 34
}

fn pwd_y(w: fb::Win) -> i32 {
    content_y(w) + 310
}

fn scan_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (w.x + w.w as i32 - 112, content_y(w) - 8, 94, 30)
}

fn row_rect(w: fb::Win, i: usize) -> (i32, i32, u32, u32) {
    (content_x(w), list_y(w) + i as i32 * 44, 414, 40)
}

fn pwd_field_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (content_x(w), pwd_y(w) + 24, 250, 30)
}

fn show_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (content_x(w) + 258, pwd_y(w) + 24, 54, 30)
}

fn connect_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (content_x(w), pwd_y(w) + 66, 86, 30)
}

fn cancel_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (content_x(w) + 96, pwd_y(w) + 66, 70, 30)
}

fn disconnect_rect(w: fb::Win) -> (i32, i32, u32, u32) {
    (content_x(w) + 176, pwd_y(w) + 66, 86, 30)
}

fn in_rect(x: i32, y: i32, r: (i32, i32, u32, u32)) -> bool {
    x >= r.0 && x < r.0 + r.2 as i32 && y >= r.1 && y < r.1 + r.3 as i32
}

fn button(x: i32, y: i32, w: u32, h: u32, label: &str, primary: bool, enabled: bool) {
    let bg = if !enabled {
        theme::CARD
    } else if primary {
        theme::CARD_SEL
    } else {
        theme::CARD
    };
    fb::rounded_rect(x, y, w, h, 8, bg);
    if primary && enabled {
        fb::frame_rect(x as u32, y as u32, w, h, theme::ACCENT);
    }
    let tw = fb::text_len_ui(label);
    let tx = x as u32 + (w.saturating_sub(tw)) / 2;
    let ty = y as u32 + (h.saturating_sub(16)) / 2;
    fb::draw_text_ui(tx, ty, label, if enabled { theme::TEXT } else { theme::DIM });
}

fn draw_signal(x: i32, y: i32, rssi: i16) {
    let level = if rssi >= -55 {
        4
    } else if rssi >= -66 {
        3
    } else if rssi >= -77 {
        2
    } else {
        1
    };
    let color = if level >= 4 {
        theme::OK
    } else if level >= 3 {
        theme::ACCENT
    } else {
        theme::WARN
    };
    for i in 0..4 {
        let h = 6 + i as u32 * 4;
        let c = if i < level { color } else { theme::LINE };
        fb::fill_rect((x + i as i32 * 5) as u32, (y + 18 - h as i32) as u32, 3, h, c);
    }
}

fn draw_ip(x: u32, y: u32, ip: [u8; 4]) {
    let mut cx = x;
    for (i, v) in ip.iter().enumerate() {
        if i > 0 {
            cx = fb::draw_text_ui(cx, y, ".", theme::TEXT);
        }
        cx = fb::draw_num_ui(cx, y, *v as u64);
    }
}

fn draw_mac(x: u32, y: u32, mac: [u8; 6]) {
    let mut cx = x;
    for (i, v) in mac.iter().enumerate() {
        if i > 0 {
            cx = fb::draw_text_ui(cx, y, ":", theme::TEXT);
        }
        let hi = v >> 4;
        let lo = v & 0x0f;
        let mut b = [b'0'; 2];
        b[0] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
        b[1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
        let s = core::str::from_utf8(&b).unwrap_or("??");
        cx = fb::draw_text_ui(cx, y, s, theme::TEXT);
    }
}

fn draw_right(w: fb::Win) {
    let x = right_x(w);
    let rw = right_w(w);
    let y = list_y(w);
    theme::card(x, y - 10, rw, 282);
    fb::draw_text_ui(x as u32 + 12, y as u32 + 2, "有线网络", theme::TEXT);

    let mut ry = y + 28;
    if !crate::net::available() {
        fb::draw_text_ui(x as u32 + 12, ry as u32, "未找到 virtio-net", theme::WARN);
        ry += 22;
        fb::draw_text_ui(x as u32 + 12, ry as u32, "启动加 -device virtio-net-device", theme::DIM);
        return;
    }

    let mac = crate::net::mac();
    let (rx, tx, conns) = crate::net::stats();
    fb::draw_text_ui(x as u32 + 12, ry as u32, "MAC", theme::DIM);
    draw_mac(x as u32 + 62, ry as u32, mac);
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "IP", theme::DIM);
    draw_ip(x as u32 + 62, ry as u32, crate::net::ip());
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "网关", theme::DIM);
    draw_ip(x as u32 + 62, ry as u32, crate::net::gw());
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "DNS", theme::DIM);
    draw_ip(x as u32 + 62, ry as u32, crate::net::dns());
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "收包", theme::DIM);
    fb::draw_num_ui(x as u32 + 62, ry as u32, rx as u64);
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "发包", theme::DIM);
    fb::draw_num_ui(x as u32 + 62, ry as u32, tx as u64);
    ry += 22;
    fb::draw_text_ui(x as u32 + 12, ry as u32, "连接", theme::DIM);
    fb::draw_num_ui(x as u32 + 62, ry as u32, conns as u64);

    let by = pwd_y(w);
    theme::card(x, by - 10, rw, 136);
    fb::draw_text_ui(x as u32 + 12, by as u32 + 2, "无线后端", theme::TEXT);
    let st = probe();
    let mut yy = by + 28;
    fb::draw_text_ui(x as u32 + 12, yy as u32, "适配器", theme::DIM);
    fb::draw_text_ui(x as u32 + 62, yy as u32, backend_name(st.backend), theme::TEXT);
    yy += 22;
    fb::draw_text_ui(x as u32 + 12, yy as u32, "控制器", theme::DIM);
    fb::draw_text_ui(
        x as u32 + 62,
        yy as u32,
        if st.sdio_host { "SDHCI 在线" } else { "无 SDHCI" },
        if st.sdio_host { theme::OK } else { theme::DIM },
    );
    yy += 22;
    fb::draw_text_ui(x as u32 + 12, yy as u32, "SDIO", theme::DIM);
    fb::draw_text_ui(
        x as u32 + 62,
        yy as u32,
        if st.sdio_card { "CMD5 有应答" } else { "无应答" },
        if st.sdio_card { theme::OK } else { theme::DIM },
    );
    yy += 22;
    fb::draw_text_ui(x as u32 + 12, yy as u32, "进度", theme::DIM);
    fb::draw_text_ui(x as u32 + 62, yy as u32, phase_short(phase()), theme::TEXT);
}

pub fn draw(w: fb::Win) {
    let x = content_x(w);
    let y = content_y(w);

    fb::draw_text_ui(x as u32, y as u32, "无线局域网", theme::TEXT);
    let state_c = match unsafe { STATE } {
        State::Connected => theme::OK,
        State::Failed => theme::WARN,
        State::Connecting | State::Scanning => theme::ACCENT,
        _ => theme::MUTED,
    };
    theme::tag(x + 104, y - 3, state_text(), state_c);

    let sr = scan_rect(w);
    button(sr.0, sr.1, sr.2, sr.3, if unsafe { STATE == State::Scanning } { "搜索中" } else { "扫描" }, true, true);

    let ly = list_y(w);
    theme::card(x - 8, ly - 10, 430, 282);
    if unsafe { AP_N == 0 } {
        let hint = if unsafe { DEMO } {
            "演示数据加载中"
        } else {
            "点右上角“扫描”搜索附近网络"
        };
        fb::draw_text_ui(x as u32 + 18, ly as u32 + 34, hint, theme::MUTED);
        fb::draw_text_ui(x as u32 + 18, ly as u32 + 62, "无硬件时不会伪造热点", theme::DIM);
    } else {
        for i in 0..unsafe { AP_N } {
            let ry = ly + i as i32 * 44;
            let selected = unsafe { SEL == i as i8 };
            if selected {
                fb::rounded_rect(x, ry, 414, 40, 8, theme::CARD_SEL);
            }
            let ap = unsafe { APS[i] };
            draw_signal(x + 14, ry + 10, ap.rssi);
            let mut shown = [0u8; 20];
            let n = ap.len.min(20) as usize;
            shown[..n].copy_from_slice(&ap.ssid[..n]);
            let ssid = core::str::from_utf8(&shown[..n]).unwrap_or("?");
            fb::draw_text_ui(x as u32 + 42, ry as u32 + 12, ssid, if selected { theme::TEXT } else { theme::SUB });
            let right = if unsafe { STATE == State::Connected && SEL == i as i8 } {
                "已连接"
            } else {
                ap.sec.label()
            };
            let rw = fb::text_len_ui(right);
            fb::draw_text_ui(x as u32 + 404 - rw, ry as u32 + 12, right, if unsafe { STATE == State::Connected && SEL == i as i8 } { theme::OK } else { theme::DIM });
        }
    }

    let py = pwd_y(w);
    theme::card(x - 8, py - 10, 430, 136);
    let title = if unsafe { SEL >= 0 } {
        unsafe { APS[SEL as usize].ssid() }
    } else {
        "选择热点后输入密码"
    };
    fb::draw_text_ui(x as u32 + 12, py as u32 + 2, title, theme::TEXT);

    let fr = pwd_field_rect(w);
    let selected_sec = if unsafe { SEL >= 0 } {
        unsafe { APS[SEL as usize].sec }
    } else {
        Sec::Unknown
    };
    let field_enabled = selected_sec != Sec::Open;
    fb::rounded_rect(fr.0, fr.1, fr.2, fr.3, 8, if unsafe { EDITING } { theme::CARD_SEL } else { theme::CARD });
    if unsafe { EDITING } {
        fb::frame_rect(fr.0 as u32, fr.1 as u32, fr.2, fr.3, theme::ACCENT);
    }
    if !field_enabled {
        fb::draw_text_ui(fr.0 as u32 + 10, fr.1 as u32 + 7, "开放网络 · 无需密码", theme::DIM);
    } else if unsafe { PWD_LEN == 0 } {
        fb::draw_text_ui(fr.0 as u32 + 10, fr.1 as u32 + 7, "输入 Wi-Fi 密码", theme::DIM);
    } else if unsafe { SHOW_PWD } {
        let pwd = unsafe { core::str::from_utf8(&PWD[..PWD_LEN]).unwrap_or("") };
        fb::draw_text_ui(fr.0 as u32 + 10, fr.1 as u32 + 7, pwd, theme::TEXT);
    } else {
        for i in 0..unsafe { PWD_LEN } {
            fb::draw_text_ui(fr.0 as u32 + 10 + i as u32 * 8, fr.1 as u32 + 7, "*", theme::TEXT);
        }
    }

    let sr2 = show_rect(w);
    button(sr2.0, sr2.1, sr2.2, sr2.3, if unsafe { SHOW_PWD } { "隐藏" } else { "显示" }, false, field_enabled);

    let cr = connect_rect(w);
    button(cr.0, cr.1, cr.2, cr.3, "连接", true, unsafe { SEL >= 0 });
    let ca = cancel_rect(w);
    button(ca.0, ca.1, ca.2, ca.3, "取消", false, unsafe { SEL >= 0 });
    let dr = disconnect_rect(w);
    button(dr.0, dr.1, dr.2, dr.3, "断开", false, unsafe { STATE == State::Connected });

    let m = msg();
    if !m.is_empty() {
        let mc = if unsafe { STATE == State::Failed } { theme::WARN } else if unsafe { STATE == State::Connected } { theme::OK } else { theme::MUTED };
        fb::draw_text_ui(x as u32 + 12, py as u32 + 106, m, mc);
    }

    draw_right(w);
}

pub fn hit(w: fb::Win, x: i32, y: i32) -> Option<Act> {
    if x < w.x || x >= w.x + w.w as i32 || y < w.y || y >= w.y + w.h as i32 {
        return None;
    }
    if in_rect(x, y, scan_rect(w)) {
        return Some(Act::Scan);
    }
    for i in 0..unsafe { AP_N } {
        if in_rect(x, y, row_rect(w, i)) {
            return Some(Act::Select(i));
        }
    }
    if in_rect(x, y, pwd_field_rect(w)) {
        return Some(Act::EditPwd);
    }
    if in_rect(x, y, show_rect(w)) {
        return Some(Act::TogglePwd);
    }
    if in_rect(x, y, connect_rect(w)) {
        return Some(Act::Connect);
    }
    if in_rect(x, y, cancel_rect(w)) {
        return Some(Act::Cancel);
    }
    if in_rect(x, y, disconnect_rect(w)) {
        return Some(Act::Disconnect);
    }
    None
}

// Aster Kernel — 内置浏览器（窗口 3）
//
// 流水线：地址 → net::http_get 拉字节 → html::parse 排版 → 这里画到窗口里。
// 没有 DNS（NET-4 才做），地址只认 IP:port/path；本地有内置起始页，断网也能开。
#![allow(static_mut_refs)]

use crate::fb;
use crate::html;

pub const HOME: &[u8] = include_bytes!("../../assets/web/home.html");
static HOME_URL: &str = "http://aster.local/home";

static mut SCROLL: i32 = 0;
static mut URL: [u8; 96] = [0; 96];
static mut URLN: usize = 0;
static mut TITLE: [u8; 128] = [0; 128];
static mut TITLEN: usize = 0;
static mut TLS_NOTE: [u8; 96] = [0; 96];
static mut TLS_NL: usize = 0;
static mut STATUS: u8 = 0; // 0 就绪 1 加载中 2 出错
static mut ERRMSG: u8 = 0; // 1 无网络 2 拉取失败 3 地址不认
static mut TOPS: [u32; html::MAX_LINES] = [0; html::MAX_LINES];
static mut TOTAL: u32 = 0;
static mut VIEW_H: u32 = 0;
static mut VIEW_W: u32 = 0;

// 地址栏可编辑 + 后退历史（电脑模式的基本手感）
static mut EDITING: bool = false;
static mut SEL: bool = false; // 全选态：点进地址栏时选中整条，第一次输入就覆盖
static mut BUF: [u8; 160] = [0; 160];
static mut BLEN: usize = 0;
const HIST_MAX: usize = 8;
static mut HURL: [[u8; 96]; HIST_MAX] = [[0; 96]; HIST_MAX];
static mut HN: [usize; HIST_MAX] = [0; HIST_MAX];
static mut HCUR: usize = 0;
static mut HCNT: usize = 0;

fn row_h(kind: u8) -> u32 {
    match kind {
        1 => 34,
        2 => 26,
        7 => 18,
        // 表格行：表头行留一点呼吸，正文行与普通行同高，滚动位置才对得上
        11 => 23,
        8 => 10,
        9 => {
            let ih = crate::img::height();
            if ih > 0 {
                ih + 14
            } else {
                21
            }
        }
        _ => 21,
    }
}

/// 一行的 href（img 行里存的是 src）转成 UTF-8
fn line_href<'a>(l: &'a html::Line) -> &'a str {
    let mut n = 0usize;
    while n < 72 && l.href[n] != 0 {
        n += 1;
    }
    core::str::from_utf8(&l.href[..n]).unwrap_or("")
}

/// 内置图：按文件名从 assets 里挑（只有一张 logo，够演示）
fn builtin_img(name: &str) -> Option<&'static [u8]> {
    if name.ends_with("logo.png") {
        Some(include_bytes!("../../assets/web/logo.png"))
    } else {
        None
    }
}

/// 走网络取一张图：http://ip:port/path → body 字节
fn http_img(name: &str) -> Option<&'static [u8]> {
    let rest = name.strip_prefix("http://")?;
    let colon = rest.find(':')?;
    let ip_s = &rest[..colon];
    let after = &rest[colon + 1..];
    let slash = after.find('/').unwrap_or(after.len());
    let port_s = &after[..slash];
    let path = if slash < after.len() { &after[slash..] } else { "/" };
    let mut ip = [0u8; 4];
    let mut part = 0usize;
    let mut acc = 0u32;
    let mut digits = 0u32;
    for c in ip_s.bytes() {
        if c == b'.' {
            if part >= 4 {
                return None;
            }
            ip[part] = acc as u8;
            part += 1;
            acc = 0;
            digits = 0;
        } else if c.is_ascii_digit() {
            acc = acc * 10 + (c - b'0') as u32;
            digits += 1;
        } else {
            return None;
        }
    }
    if part != 3 || digits == 0 {
        return None;
    }
    ip[3] = acc as u8;
    let port: u16 = port_s.parse().ok()?;
    if crate::net::http_get(ip, port, path, ip_s, 3000) < 0 {
        return None;
    }
    let raw = crate::net::cli_data();
    let mut i = 0usize;
    while i + 3 < raw.len() {
        if raw[i] == b'\r' && raw[i + 1] == b'\n' && raw[i + 2] == b'\r' && raw[i + 3] == b'\n' {
            return Some(&raw[i + 4..]);
        }
        i += 1;
    }
    None
}

/// 页面里第一张图去取一下（本地/网络都走这里）
fn load_images() {
    let n = html::count();
    for i in 0..n {
        let l = html::get(i);
        if l.kind != 9 || l.href[0] == 0 {
            continue;
        }
        let name = line_href(&l);
        if crate::img::is_loaded(name) {
            return;
        }
        crate::img::clear();
        let data = if name.starts_with("aster://") {
            builtin_img(name)
        } else if name.starts_with("http://") {
            http_img(name)
        } else {
            None
        };
        if let Some(d) = data {
            let _ = crate::img::load(name, d);
        }
        return;
    }
}

fn relayout() {
    let n = html::count();
    let mut acc = 0u32;
    unsafe {
        for i in 0..n {
            TOPS[i] = acc;
            acc += row_h(html::get(i).kind);
        }
        TOTAL = acc;
    }
}

fn set_url(u: &str) {
    unsafe {
        URL = [0; 96];
        URLN = 0;
        for b in u.as_bytes() {
            if URLN + 1 >= URL.len() {
                break;
            }
            URL[URLN] = *b;
            URLN += 1;
        }
    }
}

fn set_title_from_doc() {
    let mut buf = [0u8; 128];
    let n = html::title_utf8(&mut buf);
    unsafe {
        TITLE = [0; 128];
        TITLEN = n;
        for i in 0..n {
            TITLE[i] = buf[i];
        }
    }
}

pub fn url_str() -> &'static str {
    unsafe { core::str::from_utf8_unchecked(&URL[..URLN]) }
}

pub fn title_str() -> &'static str {
    unsafe { core::str::from_utf8_unchecked(&TITLE[..TITLEN]) }
}

pub fn status() -> u8 {
    unsafe { STATUS }
}

pub fn scroll_by(d: i32) {
    unsafe {
        let maxv = (TOTAL.saturating_sub(VIEW_H)) as i32;
        let mut s = SCROLL + d;
        if s < 0 {
            s = 0;
        }
        if s > maxv {
            s = maxv;
        }
        SCROLL = s;
    }
    fb::win_touch(3);
}

pub fn scroll_reset() {
    unsafe {
        SCROLL = 0;
    }
}

pub fn max_scroll() -> i32 {
    unsafe { (TOTAL.saturating_sub(VIEW_H)) as i32 }
}

pub fn scroll_to(v: i32) {
    let m = max_scroll();
    let c = if v < 0 { 0 } else if v > m { m } else { v };
    unsafe {
        SCROLL = c;
    }
}

pub fn scroll_pos() -> i32 {
    unsafe { SCROLL }
}

pub fn open_home() {
    html::parse(HOME, HOME_URL);
    load_images();
    relayout();
    set_url("aster://home");
    set_title_from_doc();
    unsafe {
        STATUS = 0;
        ERRMSG = 0;
        SCROLL = 0;
    }
    fb::win_touch(3);
}

fn err_page(msg: &str) {
    // 出错也画一页，总比空白强：写明哪一步没成、下一步怎么办
    let mut page: [u8; 512] = [0; 512];
    let head = b"<h2>\xE5\x8A\xA0\xE8\xBD\xBD\xE5\xA4\xB1\xE8\xB4\xA5</h2><p>";
    let mut k = 0usize;
    for b in head {
        if k + 1 < page.len() {
            page[k] = *b;
            k += 1;
        }
    }
    for b in msg.as_bytes() {
        if k + 1 < page.len() {
            page[k] = *b;
            k += 1;
        }
    }
    let tail = b"</p><hr><p>\xE6\x9C\xAC\xE5\x9C\xB0\xE8\xB5\xB7\xE5\xA7\x8B\xE9\xA1\xB5\xEF\xBC\x9A\xE8\xBE\x93\xE5\x85\xA5 web home</p>";
    for b in tail {
        if k + 1 < page.len() {
            page[k] = *b;
            k += 1;
        }
    }
    html::parse(&page[..k], HOME_URL);
    relayout();
    set_title_from_doc();
    unsafe {
        STATUS = 2;
    }
    fb::win_touch(3);
}

/// TLS 握手成功后由 tls_conn 写进来：页脚显示"证书：<CN>"
pub fn set_tls_note(cn: &[u8]) {
    unsafe {
        let n = cn.len().min(TLS_NOTE.len());
        TLS_NOTE[..n].copy_from_slice(&cn[..n]);
        TLS_NL = n;
    }
}

pub fn editing() -> bool { unsafe { EDITING } }

/// 点地址栏：把当前地址原样放进输入框，光标在末尾
pub fn begin_edit() {
    unsafe {
        let cur = url_str();
        BLEN = 0;
        for b in cur.as_bytes() {
            if BLEN + 2 >= BUF.len() { break; }
            BUF[BLEN] = *b;
            BLEN += 1;
        }
        EDITING = true;
        SEL = true;
    }
    fb::win_touch(3);
}

pub fn cancel_edit() {
    unsafe { EDITING = false; }
    fb::win_touch(3);
}

/// 地址栏按键：返回是否消费。Enter 打开、Esc 取消、退格删一个字符。
pub fn key(c: u8) -> bool {
    unsafe {
        if !EDITING {
            return false;
        }
        match c {
            0x1b => {
                EDITING = false;
                SEL = false;
            }
            b'\r' | b'\n' => {
                EDITING = false;
                SEL = false;
                if BLEN > 0 {
                    let mut sv = [0u8; 160];
                    sv[..BLEN].copy_from_slice(&BUF[..BLEN]);
                    // 打开失败也要把地址留在栏里，方便改了再试
                    open_addr(core::str::from_utf8(&sv[..BLEN]).unwrap_or(""));
                }
            }
            0x7f | 0x08 => {
                if SEL { BLEN = 0; SEL = false; }
                else if BLEN > 0 { BLEN -= 1; }
            }
            _ => {
                if (0x20..=0x7e).contains(&c) && BLEN + 1 < BUF.len() {
                    if SEL { BLEN = 0; SEL = false; }
                    BUF[BLEN] = c;
                    BLEN += 1;
                }
            }
        }
    }
    fb::win_touch(3);
    true
}

fn hist_push(u: &str) {
    unsafe {
        // 在当前位置之后写入，并把旧的"前进"记录截掉
        if HCNT > 0 && HCUR + 1 < HCNT {
            HCNT = HCUR + 1;
        }
        if HCNT == HIST_MAX {
            // 满了整体左移一格
            for i in 1..HIST_MAX {
                HURL[i - 1] = HURL[i];
                HN[i - 1] = HN[i];
            }
            HCNT = HIST_MAX - 1;
        }
        let idx = HCNT;
        HURL[idx] = [0; 96];
        HN[idx] = 0;
        for b in u.as_bytes() {
            if HN[idx] + 1 >= 96 { break; }
            HURL[idx][HN[idx]] = *b;
            HN[idx] += 1;
        }
        HCUR = idx;
        HCNT += 1;
    }
}

pub fn can_back() -> bool { unsafe { HCUR > 0 } }

pub fn back() -> bool {
    if !can_back() {
        return false;
    }
    unsafe {
        HCUR -= 1;
        let n = HN[HCUR];
        let u = core::str::from_utf8(&HURL[HCUR][..n]).unwrap_or("");
        let mut sv = [0u8; 96];
        sv[..n].copy_from_slice(&HURL[HCUR][..n]);
        let _ = u;
        open_addr_ex(core::str::from_utf8(&sv[..n]).unwrap_or(""), false)
    }
}

/// 打开地址：`10.0.2.2:8088/`、`http://…`，也认 `aster://home`
pub fn open_addr(addr: &str) -> bool {
    let a = addr.trim();
    // 地址栏里既不是 URL 也不是 IP 的，当站内搜索。
    if !a.is_empty()
        && !a.contains("://")
        && !a.contains('.')
        && !a.contains(':')
        && !a.starts_with('/')
    {
        let mut b = [0u8; 160];
        let mut k = 0usize;
        for c in "aster://search?q=".bytes() {
            b[k] = c;
            k += 1;
        }
        for c in a.as_bytes() {
            if k + 1 >= b.len() {
                break;
            }
            b[k] = *c;
            k += 1;
        }
        let u = core::str::from_utf8(&b[..k]).unwrap_or("aster://home");
        return open_addr_ex(u, true);
    }
    open_addr_ex(addr, true)
}


// ───────────────────── 本地站点（aster://） ─────────────────────
//
// 线上官网走 Cloudflare：ECDHE + AES-GCM + 真实 CA。内置 TLS 只认
// RSA 密钥交换 + AES-128-CBC + 自带测试根，握手必然被拒。所以官网在这里
// 用编译进内核的快照打开，另配一个站内搜索，不依赖网络。

static SITE: &[u8] = include_bytes!("site.html");
const SBUF_CAP: usize = 7168;
static mut SBUF: [u8; SBUF_CAP] = [0; SBUF_CAP];

fn sb_push(out: &mut [u8], k: &mut usize, s: &str) {
    for b in s.as_bytes() {
        if *k + 1 >= out.len() {
            return;
        }
        out[*k] = *b;
        *k += 1;
    }
}

fn sb_ch(out: &mut [u8], k: &mut usize, c: u8) {
    if *k + 1 < out.len() {
        out[*k] = c;
        *k += 1;
    }
}

/// 站点快照的可见文字（去标签、压空白），只做一次，存静态区
const PLAIN_CAP: usize = 6144;
static mut PLAIN: [u8; PLAIN_CAP] = [0; PLAIN_CAP];
static mut PLAIN_N: usize = 0;

fn site_plain() {
    let out = unsafe { &mut *core::ptr::addr_of_mut!(PLAIN) };
    let mut k = 0usize;
    let mut i = 0usize;
    let mut last_space = true;
    while i < SITE.len() && k + 2 < out.len() {
        let b = SITE[i];
        if b == b'<' {
            while i < SITE.len() && SITE[i] != b'>' {
                i += 1;
            }
            i += 1;
            // 块级标签当空格，避免两段粘在一起
            if !last_space {
                out[k] = b' ';
                k += 1;
                last_space = true;
            }
            continue;
        }
        if b == b'\n' || b == b'\r' || b == b'\t' || b == b' ' {
            if !last_space {
                out[k] = b' ';
                k += 1;
                last_space = true;
            }
            i += 1;
            continue;
        }
        out[k] = b;
        k += 1;
        last_space = false;
        i += 1;
    }
    unsafe {
        PLAIN_N = k;
    }
}

fn lower(b: u8) -> u8 {
    if b.is_ascii_uppercase() { b + 32 } else { b }
}

fn find_at(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let mut i = from;
    while i + needle.len() <= hay.len() {
        let mut ok = true;
        let mut j = 0usize;
        while j < needle.len() {
            if lower(hay[i + j]) != lower(needle[j]) {
                ok = false;
                break;
            }
            j += 1;
        }
        if ok {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn ctx_bound_left(p: &[u8], mut i: usize) -> usize {
    while i > 0 && (p[i] & 0xC0) == 0x80 {
        i -= 1;
    }
    i
}

fn ctx_bound_right(p: &[u8], mut i: usize) -> usize {
    while i < p.len() && (p[i] & 0xC0) == 0x80 {
        i += 1;
    }
    i
}

/// 站内搜索：结果写进 SBUF，返回长度
fn build_search(kw: &str) -> usize {
    site_plain();
    let plain = unsafe { &*core::ptr::addr_of!(PLAIN) };
    let pn = unsafe { PLAIN_N };
    let p = &plain[..pn];
    let out = unsafe { &mut *core::ptr::addr_of_mut!(SBUF) };
    let mut k = 0usize;
    sb_push(out, &mut k, "<h2>站内搜索：");
    // 关键词原样回显（转义掉尖括号）
    for b in kw.as_bytes() {
        match *b {
            b'<' | b'>' | b'&' => sb_ch(out, &mut k, b' '),
            _ => sb_ch(out, &mut k, *b),
        }
    }
    sb_push(out, &mut k, "</h2>");

    let needle = kw.as_bytes();
    let mut hits = 0usize;
    let mut from = 0usize;
    let mut first = true;
    while hits < 24 {
        let at = match find_at(p, from, needle) {
            Some(x) => x,
            None => break,
        };
        hits += 1;
        if first {
            sb_push(out, &mut k, "<p>站点快照 v1.0.12 · 命中如下</p><ul>");
            first = false;
        }
        let l = ctx_bound_left(p, at.saturating_sub(46));
        let r = ctx_bound_right(p, (at + needle.len() + 54).min(p.len()));
        sb_push(out, &mut k, "<li>");
        for b in &p[l..r] {
            match *b {
                b'<' | b'>' => sb_ch(out, &mut k, b' '),
                b'&' => sb_push(out, &mut k, "and"),
                _ => sb_ch(out, &mut k, *b),
            }
        }
        sb_push(out, &mut k, "</li>");
        from = at + needle.len();
    }
    if hits == 0 {
        sb_push(out, &mut k, "<p>没有命中。试试：浅色、AsterFS、RSA、树莓派、星语、开机、下载。</p>");
    } else {
        sb_push(out, &mut k, "</ul>");
    }
    sb_push(out, &mut k, "<p>aster://home 回首页；地址栏直接输词也是搜索。</p>");
    k
}

/// 渲染一段本地 HTML
fn render_local(body: &[u8], url: &str) -> bool {
    html::parse(body, "aster://");
    relayout();
    set_url(url);
    set_title_from_doc();
    unsafe {
        STATUS = 0;
        ERRMSG = 0;
        SCROLL = 0;
    }
    fb::win_touch(3);
    true
}

fn open_local(addr: &str) -> bool {
    let rest = &addr[8..]; // 去掉 aster://
    let mut host = rest;
    let mut query = "";
    if let Some(p) = rest.find('?') {
        host = &rest[..p];
        query = &rest[p + 1..];
    }
    let host = host.trim_end_matches('/');
    match host {
        "" | "home" | "site" | "start" => render_local(SITE, "aster://home"),
        "search" | "s" => {
            let mut kw = query;
            if let Some(p) = kw.find("q=") {
                kw = &kw[p + 2..];
            }
            let mut kb = [0u8; 120];
            let mut kn = 0usize;
            for b in kw.as_bytes() {
                let c = if *b == b'+' { b' ' } else { *b };
                if kn + 1 >= kb.len() {
                    break;
                }
                kb[kn] = c;
                kn += 1;
            }
            let kw = core::str::from_utf8(&kb[..kn]).unwrap_or("");
            if kw.trim().is_empty() {
                err_page("站内搜索用法：aster://search?q=浅色");
                return false;
            }
            let n = build_search(kw.trim());
            let buf = unsafe { &*core::ptr::addr_of!(SBUF) };
            let mut u = [0u8; 96];
            let mut uk = 0usize;
            for b in b"aster://search?q=" {
                u[uk] = *b;
                uk += 1;
            }
            for b in kw.trim().as_bytes() {
                if uk + 1 >= u.len() {
                    break;
                }
                u[uk] = *b;
                uk += 1;
            }
            let us = core::str::from_utf8(&u[..uk]).unwrap_or("aster://search");
            render_local(&buf[..n], us)
        }
        _ => {
            err_page("未知本地页面。可用：aster://home、aster://search?q=关键词");
            false
        }
    }
}



pub fn open_addr_ex(addr: &str, push: bool) -> bool {
    if addr.starts_with("aster://") {
        let ok = open_local(addr);
        if ok && push {
            hist_push(addr);
        }
        return ok;
    }
    let https = addr.starts_with("https://");
    let a = if let Some(p) = addr.find("://") {
        &addr[p + 3..]
    } else {
        addr
    };
    // host[:port][/path]
    let mut host = a;
    let mut port: u16 = if https { 443 } else { 80 };
    let mut path = "/";
    if let Some(p) = a.find('/') {
        host = &a[..p];
        path = &a[p..];
    }
    // host@ip[:port]：DNS 不可用时直接指定地址，证书仍按 host 校验
    let mut hostfix: Option<&str> = None;
    if let Some(p) = host.find('@') {
        hostfix = Some(&host[p + 1..]);
        host = &host[..p];
    }
    if let Some(p) = host.find(':') {
        port = host[p + 1..].parse().unwrap_or(if https { 443 } else { 80 });
        host = &host[..p];
    }
    // 点分 IP 直接用；带字母的走 DNS（NET-4）
    let ip = match hostfix {
        Some(f) => {
            let (fh, fp) = match f.find(':') {
                Some(p) => (&f[..p], f[p + 1..].parse::<u16>().ok()),
                None => (f, None),
            };
            if let Some(x) = fp { port = x; }
            match crate::net::parse_ip(fh) {
                Some(x) => x,
                None => {
                    err_page("“@”后面要跟点分 IP，例如 https://xmwx.pages.dev@104.21.32.1/");
                    return false;
                }
            }
        }
        None => match crate::net::parse_ip(host) {
            Some(x) => x,
            None => match crate::net::resolve(host, 900) {
                Some(x) => x,
                None => {
                    err_page("DNS 没解析出来。可以写 https://域名@IP/ 直接指定服务器地址，证书仍按域名校验。");
                    return false;
                }
            },
        },
    };

    if !crate::net::available() {
        err_page("没有 virtio-net。启动时加 -device virtio-net-device,netdev=n0 再试。");
        return false;
    }
    unsafe {
        STATUS = 1;
    }
    unsafe { TLS_NL = 0; }
    let n = if https {
        crate::tls_conn::https_get(ip, port, host, path, 4000)
    } else {
        crate::net::http_get(ip, port, path, host, 3000)
    };
    if n < 0 {
        err_page(match n {
            -2 => "ARP 拿不到对方 MAC（对端不在同一网段？）",
            -3 => "连不上或没收到数据（端口、路径对得上吗）",
            -4 => "响应超过 16 KiB 缓冲",
            -10 => "TLS：连不上或握手半途断了（端口 443？服务端开了吗）",
            -11 => "TLS：服务端没有可用的 ECDHE 套件（只支持 ECDHE-ECDSA/RSA + AES-128-GCM）",
            -12 => "TLS：证书链验不过（不在内置公共根里、域名不匹配或签名不对），不假装安全",
            -13 => "TLS：Finished 校验不过（密钥推导或抄本哈希对不上）",
            _ => "网络没就绪",
        });
        unsafe {
            set_url(addr);
        }
        return false;
    }
    let raw = crate::net::cli_data();
    // 跳过响应头
    let mut body = raw;
    let mut i = 0usize;
    while i + 3 < raw.len() {
        if raw[i] == b'\r' && raw[i + 1] == b'\n' && raw[i + 2] == b'\r' && raw[i + 3] == b'\n' {
            body = &raw[i + 4..];
            break;
        }
        i += 1;
    }
    html::parse(body, "http://10.0.2.2");
    load_images();
    relayout();
    set_url(addr);
    if push { hist_push(addr); }
    set_title_from_doc();
    unsafe {
        STATUS = 0;
        ERRMSG = 0;
        SCROLL = 0;
    }
    fb::win_touch(3);
    true
}

/// 把一行的 cells 转成 UTF-8 交给 draw_text
fn line_utf8(l: &html::Line, out: &mut [u8; 256]) -> usize {
    let mut k = 0usize;
    for i in 0..l.len as usize {
        let cp = l.cells[i];
        if cp == 0 || cp == 0xFFFF {
            continue;
        }
        let ch = core::char::from_u32(cp as u32).unwrap_or('?');
        let mut buf = [0u8; 4];
        for b in ch.encode_utf8(&mut buf).as_bytes() {
            if k + 1 >= out.len() {
                return k;
            }
            out[k] = *b;
            k += 1;
        }
    }
    k
}

pub fn draw(x: u32, y: u32, w: u32, h: u32) {
    unsafe {
        VIEW_W = w;
        VIEW_H = h;
    }
    let bar_h = 38u32;
    if h <= bar_h + 20 || w < 200 {
        return;
    }

    // 地址栏：[首页] 地址 网址 …… 标题 ●就绪
    fb::fill_rect(x + 8, y + 3, w - 16, 1, 0xe8eef6);
    let back_x = x + 10;
    let back_on = can_back();
    fb::draw_text_ui(back_x, y + 9, "< 后退", if back_on { fb::ACCENT } else { fb::DIM });
    let home_x = x + 58;
    fb::draw_text_ui(home_x, y + 9, "首页", fb::ACCENT);
    fb::fill_rect(home_x + 40, y + 7, 1, 16, 0xe8eef6);
    let u = url_str();
    fb::draw_text_ui(home_x + 48, y + 9, "地址 ", fb::DIM);
    let ulen = home_x + 48 + fb::text_len_ui("地址 ");
    unsafe {
        if EDITING {
            let b = core::str::from_utf8(&BUF[..BLEN]).unwrap_or("");
            fb::fill_rect(ulen - 2, y + 5, (w - (ulen - x) - 90).min(600), 22, 0xeef3fa);
            if SEL && BLEN > 0 {
                // 全选态：整条地址铺一层选中色，和 PC 浏览器点地址栏一致
                fb::fill_rect(ulen, y + 7, fb::text_len_ui(b) + 2, 18, 0xcfe0ff);
            }
            fb::draw_text_ui(ulen + 2, y + 9, b, fb::TEXT);
            let cx = ulen + 2 + fb::text_len_ui(b);
            fb::fill_rect(cx + 1, y + 9, 1, 16, fb::ACCENT);
            if BLEN == 0 {
                fb::draw_text_ui(ulen + 2, y + 9, "输入网址后回车", fb::DIM);
            }
        } else {
            fb::draw_text_ui(ulen, y + 9, u, fb::TEXT);
        }
    }
    let st = unsafe { STATUS };
    let (dot, lab) = match st {
        1 => (fb::WARN, "加载中"),
        2 => (fb::ERR, "失败"),
        _ => (fb::OK, "就绪"),
    };
    fb::circle((x + w - 44) as i32, (y + 17) as i32, 4, dot, 255);
    fb::draw_text_ui(x + w - 34, y + 9, lab, fb::TEXT2);

    // 页面标题右对齐放在状态点前；位置跟 URL 撞上就干脆不画（标题栏里已有窗口名）
    let t = title_str();
    if !t.is_empty() {
        let tw = fb::text_len_ui(t);
        let tx = (x + w - 74).saturating_sub(tw);
        if tx > ulen + 24 + 16 {
            fb::draw_text_ui(tx, y + 9, t, fb::ACCENT);
        }
    }
    fb::fill_rect(x + 8, y + bar_h - 4, w - 16, 1, 0xe5ebf3);

    // 内容
    let cy = y + bar_h;
    let ch = h - bar_h - 8;
    let n = html::count();
    let sc = unsafe { SCROLL };
    let mut drawn = 0usize;
    for i in 0..n {
        let top = unsafe { TOPS[i] };
        let yy = top as i32 - sc + cy as i32;
        if yy + 30 < cy as i32 {
            continue;
        }
        if yy > (cy + ch) as i32 {
            break;
        }
        let l = html::get(i);
        if l.kind == 8 {
            continue;
        }
        let lx = x + 16 + (l.indent as u32) * 8;
        let lw = w - 36;
    let _ = lw;
        match l.kind {
            1 => {
                let mut b = [0u8; 256];
                let k = line_utf8(&l, &mut b);
                let s = core::str::from_utf8(&b[..k]).unwrap_or("");
                fb::draw_text(lx, yy as u32 + 2, s, fb::TEXT, 2);
                let uw = (fb::text_len(s, 2)).min(lw);
                fb::fill_rect(lx, yy as u32 + 30, uw, 2, fb::ACCENT);
            }
            2 => {
                let mut b = [0u8; 256];
                let k = line_utf8(&l, &mut b);
                let s = core::str::from_utf8(&b[..k]).unwrap_or("");
                fb::draw_text(lx, yy as u32 + 3, s, fb::ACCENT, 1);
                fb::fill_rect(lx, yy as u32 + 22, 18, 2, fb::ACCENT);
            }
            3 => {
                let mut b = [0u8; 256];
                let k = line_utf8(&l, &mut b);
                let s = core::str::from_utf8(&b[..k]).unwrap_or("");
                fb::draw_text(lx, yy as u32 + 2, s, fb::TEXT, 1);
            }
            7 => {
                fb::fill_rect(x + 16, yy as u32 + 6, w - 40, 1, 0xdde5f0);
            }
            9 => {
                let name = line_href(&l);
                if crate::img::is_loaded(name) && crate::img::height() > 0 {
                    crate::img::draw(lx, yy as u32 + 4, lw, 320);
                } else {
                    let mut b = [0u8; 256];
                    let k = line_utf8(&l, &mut b);
                    let s2 = core::str::from_utf8(&b[..k]).unwrap_or("");
                    fb::draw_text(lx, yy as u32 + 2, s2, fb::DIM, 1);
                }
            }
            _ => {
                let mut b = [0u8; 256];
                let k = line_utf8(&l, &mut b);
                let s = core::str::from_utf8(&b[..k]).unwrap_or("");
                let color = match l.kind {
                    4 => fb::ACCENT,
                    5 => 0x9fd6a0,
                    9 => fb::DIM,
                    11 => fb::TEXT,
                    10 => 0xc3cbd8,
                    _ => fb::TEXT2,
                };
                fb::draw_text(lx, yy as u32 + 2, s, color, 1);
                // 表头行压一条细线，正文行只靠对齐说话
                if l.kind == 11 {
                    fb::fill_rect(x + 16, yy as u32 + 21, w - 40, 1, 0xdde5f0);
                }
                if l.kind == 4 {
                    // 链接下划线
                    fb::fill_rect(lx, yy as u32 + 19, fb::text_len(s, 1).min(lw), 1, fb::ACCENT);
                }
            }
        }
        drawn += 1;
        if drawn > 60 {
            break;
        }
    }

    // 滚动条：只有内容超高才出现。细轨 + 半透明滑块，别抢正文的视线
    if unsafe { TOTAL } > ch {
        let track_w = 4u32;
        let track_x = x + w - track_w - 4;
        fb::rounded_rect(track_x as i32, (cy + 4) as i32, track_w, ch - 8, 2, 0xccd8e6);
        let maxv = max_scroll().max(1) as u32;
        let total = unsafe { TOTAL };
        let th = ((ch as u64 * ch as u64 / total.max(1) as u64) as u32 + 18)
            .min(ch - 12);
        let travel = ch - 12 - th;
        let off = (travel as u64 * sc.max(0) as u64 / maxv as u64) as u32;
        fb::rounded_rect_alpha(
            track_x as i32 - 1,
            (cy + 4 + off) as i32,
            6,
            th,
            3,
            fb::ACCENT,
            120,
        );
    }
}

/// 点击内容区：命中带 href 的行就返回目标地址
static mut HREF_BUF: [u8; 72] = [0; 72];

pub fn link_at(x: u32, y: u32, win_y: u32, win_h: u32) -> Option<&'static str> {
    let bar_h = 38u32;
    let cy = win_y + bar_h;
    if y < cy || y > win_h {
        return None;
    }
    let sc = unsafe { SCROLL };
    let ry = (y - cy) as i32 + sc;
    let n = html::count();
    for i in 0..n {
        let top = unsafe { TOPS[i] } as i32;
        let hh = row_h(html::get(i).kind) as i32;
        if ry >= top && ry < top + hh {
            let l = html::get(i);
            if l.href[0] != 0 {
                let mut end = 0usize;
                while end < 72 && l.href[end] != 0 {
                    end += 1;
                }
                unsafe {
                    HREF_BUF = [0; 72];
                    for k in 0..end {
                        HREF_BUF[k] = l.href[k];
                    }
                    return Some(core::str::from_utf8_unchecked(&HREF_BUF[..end]));
                }
            }
            return None;
        }
    }
    let _ = x;
    None
}

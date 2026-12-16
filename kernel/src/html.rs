// Aster Kernel — 极简 HTML 解析与块级排版
//
// 目标不是"兼容浏览器"，是**把一段真实 HTML 排成能读的文字**：
// 认标题、段落、列表、分隔线、链接、代码，折叠空白，按窗宽自动折行。
// 不做 CSS 层叠、不解码图片（img 占位或走 img.rs 真解码）；表格按列宽对齐排（v1.0.8）。
//
// 输出是一串"行"（Line），窗口滚动就是在这串行上平移 ——
// 排版只算一次，滚动只改偏移。
#![allow(static_mut_refs)]

pub const MAX_LINES: usize = 320;
pub const CELLS: usize = 96;
/// 一行最宽（半角单位）：ASCII 1，汉字 2
pub const MAXW: usize = 76;

/// 表格缓冲：先攒完 `<table>` 再一次排版，才有列宽可算。
/// 一屏正文只有 320 行，40 行 × 6 列 × 36 字足够读真实规格表了。
const TBL_ROWS: usize = 40;
const TBL_COLS: usize = 6;
const TBL_CELL: usize = 36;
/// 列宽上限（半角单位），避免一列吃掉整行
const TBL_COLW: usize = 18;

/// kind：0 正文　1 h1　2 h2　3 h3　4 链接　5 代码　6 引用　7 分隔线　8 空行　9 图片占位
/// 　　　10 表格正文行　11 表格表头行
#[derive(Clone, Copy)]
pub struct Line {
    pub cells: [u16; CELLS],
    pub len: u16,
    pub kind: u8,
    pub indent: u8,
    pub href: [u8; 72],
}

impl Line {
    pub const EMPTY: Line = Line {
        cells: [0; CELLS],
        len: 0,
        kind: 0,
        indent: 0,
        href: [0; 72],
    };
}

static mut L: [Line; MAX_LINES] = [Line::EMPTY; MAX_LINES];
static mut N: usize = 0;
static mut TITLE: [u16; 64] = [0; 64];
static mut TN: usize = 0;

static mut CUR_W: usize = 0;
static mut CUR_KIND: u8 = 0;
static mut CUR_INDENT: u8 = 0;
static mut CUR_HREF: [u8; 72] = [0; 72];
static mut IN_TITLE: bool = false;
/// 当前行是否已"封口"：flush/blank/折行之后必须开新行，不能再往里写
static mut CUR_CLOSED: bool = true;
static mut SKIP: u8 = 0;

// ---- 表格：攒行 → 算列宽 → 一次落成 Line ----
static mut TBL: [[[u16; TBL_CELL]; TBL_COLS]; TBL_ROWS] = [[[0; TBL_CELL]; TBL_COLS]; TBL_ROWS];
static mut TLEN: [[u8; TBL_COLS]; TBL_ROWS] = [[0; TBL_COLS]; TBL_ROWS];
static mut THDR: [[bool; TBL_COLS]; TBL_ROWS] = [[false; TBL_COLS]; TBL_ROWS];
static mut ROWHDR: [bool; TBL_ROWS] = [false; TBL_ROWS];
static mut IN_TBL: bool = false;
static mut TRN: usize = 0; // 当前行
static mut TCN: usize = 0; // 当前列
static mut TROW_CELLS: usize = 0; // 当前行已开的格子数
static mut TNCOL: usize = 0; // 本表最宽列数
static mut TCELL_OPEN: bool = false;
static mut TSKIP_CELL: bool = false; // 超出 6 列的多余格子直接丢
/// 统计：表数 / 总行数 / 最大列数（给 shell 与测试看，不靠猜）
static mut TSTATS: [usize; 3] = [0; 3];

pub fn count() -> usize {
    unsafe { N }
}

pub fn get(i: usize) -> Line {
    unsafe { L[i] }
}

pub fn title_utf8(out: &mut [u8; 128]) -> usize {
    unsafe {
        let mut k = 0usize;
        for i in 0..TN {
            let cp = TITLE[i];
            if cp == 0 {
                break;
            }
            let ch = core::char::from_u32(cp as u32).unwrap_or('?');
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            for b in s.as_bytes() {
                if k + 1 >= out.len() {
                    return k;
                }
                out[k] = *b;
                k += 1;
            }
        }
        k
    }
}

fn push_line(kind: u8, indent: u8) {
    unsafe {
        if N >= MAX_LINES {
            return;
        }
        let i = N;
        L[i].len = 0;
        L[i].kind = kind;
        L[i].indent = indent;
        L[i].href = CUR_HREF;
        N += 1;
        CUR_W = 0;
        CUR_CLOSED = false;
    }
}

/// 收掉当前行（有内容才有效），并把"行内状态"复位
fn flush() {
    unsafe {
        if N > 0 && CUR_W > 0 {
            CUR_W = 0;
            CUR_CLOSED = true;
            CUR_KIND = 0;
            CUR_INDENT = 0;
            CUR_HREF = [0; 72];
        }
    }
}

fn blank() {
    unsafe {
        if N >= MAX_LINES {
            return;
        }
        if N > 0 && L[N - 1].kind == 8 {
            return;
        }
        let i = N;
        L[i].len = 0;
        L[i].kind = 8;
        L[i].indent = 0;
        N += 1;
        CUR_W = 0;
        CUR_CLOSED = true;
    }
}

fn rule() {
    unsafe {
        if N >= MAX_LINES {
            return;
        }
        let i = N;
        L[i].len = 0;
        L[i].kind = 7;
        L[i].indent = 0;
        N += 1;
        CUR_W = 0;
        CUR_CLOSED = true;
    }
}

fn add_title(cp: u16) {
    unsafe {
        if TN < TITLE.len() - 1 {
            TITLE[TN] = cp;
            TN += 1;
        }
    }
}

fn add_char(cp: u16, w: usize) {
    unsafe {
        if SKIP != 0 {
            return;
        }
        if IN_TBL {
            tbl_char(cp);
            return;
        }
        if IN_TITLE {
            add_title(cp);
            return;
        }
        if CUR_CLOSED {
            push_line(CUR_KIND, CUR_INDENT);
        }
        if CUR_W + w > MAXW {
            CUR_CLOSED = true;
            push_line(CUR_KIND, CUR_INDENT);
        }
        let i = N - 1;
        let k = L[i].len as usize;
        if k + 1 < CELLS {
            L[i].cells[k] = cp;
            L[i].len += 1;
            L[i].kind = CUR_KIND;
        }
        CUR_W += w;
    }
}

fn add_space() {
    unsafe {
        if N == 0 || CUR_W == 0 {
            return;
        }
        let i = N - 1;
        let k = L[i].len as usize;
        if k > 0 && L[i].cells[k - 1] != b' ' as u16 {
            add_char(b' ' as u16, 1);
        }
    }
}


// ---------------- 表格 ----------------

fn tbl_row_clear(r: usize) {
    unsafe {
        for c in 0..TBL_COLS {
            TLEN[r][c] = 0;
            THDR[r][c] = false;
        }
        ROWHDR[r] = false;
    }
}

fn tbl_begin() {
    unsafe {
        IN_TBL = true;
        TRN = 0;
        TCN = 0;
        TROW_CELLS = 0;
        TNCOL = 0;
        TCELL_OPEN = false;
        TSKIP_CELL = false;
        for r in 0..TBL_ROWS {
            tbl_row_clear(r);
        }
    }
}

/// `<tr>`：上一行已经有格子才换行，空 `<tr>` 不占位
fn tbl_row() {
    unsafe {
        if TROW_CELLS > 0 && TRN + 1 < TBL_ROWS {
            TRN += 1;
            tbl_row_clear(TRN);
            TCN = 0;
            TROW_CELLS = 0;
            TCELL_OPEN = false;
            TSKIP_CELL = false;
        } else {
            TCN = 0;
            TCELL_OPEN = false;
            TSKIP_CELL = false;
        }
    }
}

fn tbl_cell(hdr: bool) {
    unsafe {
        if TCELL_OPEN {
            TCN += 1;
        }
        TCELL_OPEN = true;
        if TCN >= TBL_COLS {
            TSKIP_CELL = true;
            return;
        }
        TSKIP_CELL = false;
        TLEN[TRN][TCN] = 0;
        THDR[TRN][TCN] = hdr;
        if hdr {
            ROWHDR[TRN] = true;
        }
        if TROW_CELLS < TCN + 1 {
            TROW_CELLS = TCN + 1;
        }
        if TNCOL < TCN + 1 {
            TNCOL = TCN + 1;
        }
    }
}

fn cp_w(cp: u16) -> usize {
    if (cp as u32) < 0x80 { 1 } else { 2 }
}

fn tbl_char(cp: u16) {
    unsafe {
        if !IN_TBL || TSKIP_CELL || !TCELL_OPEN {
            return;
        }
        let n = TLEN[TRN][TCN] as usize;
        if n + 1 < TBL_CELL {
            TBL[TRN][TCN][n] = cp;
            TLEN[TRN][TCN] = (n + 1) as u8;
        }
    }
}

/// 格子里的空白：词间只留一个，行首不留
fn tbl_space() {
    unsafe {
        if !IN_TBL || TSKIP_CELL || !TCELL_OPEN {
            return;
        }
        let n = TLEN[TRN][TCN] as usize;
        if n == 0 || TBL[TRN][TCN][n - 1] == b' ' as u16 {
            return;
        }
        if n + 1 < TBL_CELL {
            TBL[TRN][TCN][n] = b' ' as u16;
            TLEN[TRN][TCN] = (n + 1) as u8;
        }
    }
}

/// 格子的显示宽度（半角单位），尾随空白不算
fn cell_w(r: usize, c: usize) -> usize {
    unsafe {
        let mut n = TLEN[r][c] as usize;
        while n > 0 && TBL[r][c][n - 1] == b' ' as u16 {
            n -= 1;
        }
        let mut w = 0usize;
        for k in 0..n {
            w += cp_w(TBL[r][c][k]);
        }
        w
    }
}

fn put_cp(li: usize, cp: u16) {
    unsafe {
        let k = L[li].len as usize;
        if k + 1 < CELLS {
            L[li].cells[k] = cp;
            L[li].len += 1;
        }
    }
}

/// `</table>`：算列宽，把攒下的格子一次排成 Line（kind 10 正文行 / 11 表头行）
fn tbl_end() {
    unsafe {
        IN_TBL = false;
        TSKIP_CELL = false;
        TCELL_OPEN = false;
        let rows = if TROW_CELLS > 0 { TRN + 1 } else { TRN };
        let ncol = TNCOL;
        if rows == 0 || ncol == 0 {
            return;
        }

        let mut w = [0usize; TBL_COLS];
        for c in 0..ncol {
            let mut m = 1usize;
            for r in 0..rows {
                let cw = cell_w(r, c);
                if cw > m {
                    m = cw;
                }
            }
            w[c] = m.min(TBL_COLW);
        }
        // 总宽超出行宽就削最宽的那列，保底 3，别把字挤没
        let mut total = 3 * (ncol - 1);
        for c in 0..ncol {
            total += w[c];
        }
        while total > MAXW {
            let mut widest = 0usize;
            let mut k = 0usize;
            for c in 0..ncol {
                if w[c] > widest {
                    widest = w[c];
                    k = c;
                }
            }
            if widest <= 3 {
                break;
            }
            w[k] -= 1;
            total -= 1;
        }

        TSTATS[0] += 1;
        TSTATS[1] += rows;
        if ncol > TSTATS[2] {
            TSTATS[2] = ncol;
        }

        blank();
        for r in 0..rows {
            let kind = if ROWHDR[r] { 11 } else { 10 };
            push_line(kind, 0);
            let li = N - 1;
            let mut used_line = 0usize;
            for c in 0..ncol {
                if c > 0 {
                    put_cp(li, b' ' as u16);
                    put_cp(li, b'|' as u16);
                    put_cp(li, b' ' as u16);
                    used_line += 3;
                }
                let n = TLEN[r][c] as usize;
                let mut used = 0usize;
                for k in 0..n {
                    let cp = TBL[r][c][k];
                    if cp == 0 {
                        break;
                    }
                    put_cp(li, cp);
                    used += cp_w(cp);
                }
                used_line += used;
                // 最后一列不补尾空格，行宽才等于真实内容宽
                if c + 1 < ncol {
                    let mut pad = w[c].saturating_sub(used);
                    if used_line + pad > MAXW {
                        pad = MAXW.saturating_sub(used_line);
                    }
                    while pad > 0 {
                        put_cp(li, b' ' as u16);
                        pad -= 1;
                        used_line += 1;
                    }
                }
            }
        }
        blank();
        CUR_W = 0;
        CUR_CLOSED = true;
        CUR_KIND = 0;
        CUR_INDENT = 0;
        CUR_HREF = [0; 72];
    }
}

/// 表数 / 行数合计 / 最大列数：命令 `web` 与 `make test` 都靠它，不靠肉眼
pub fn table_stats() -> (usize, usize, usize) {
    unsafe { (TSTATS[0], TSTATS[1], TSTATS[2]) }
}

fn ascii_lower(b: u8) -> u8 {
    if b >= b'A' && b <= b'Z' {
        b + 32
    } else {
        b
    }
}

fn tag_is(tag: &[u8], name: &[u8]) -> bool {
    if tag.len() < name.len() {
        return false;
    }
    for i in 0..name.len() {
        if ascii_lower(tag[i]) != name[i] {
            return false;
        }
    }
    tag.len() == name.len() || tag[name.len()] == b' ' || tag[name.len()] == b'\t' || tag[name.len()] == b'/'
}

fn attr<'a>(tag: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut i = 0usize;
    while i + key.len() <= tag.len() {
        let mut hit = true;
        for k in 0..key.len() {
            if ascii_lower(tag[i + k]) != key[k] {
                hit = false;
                break;
            }
        }
        if hit {
            let mut j = i + key.len();
            while j < tag.len() && (tag[j] == b' ' || tag[j] == b'\t') {
                j += 1;
            }
            if j < tag.len() && tag[j] == b'=' {
                j += 1;
                while j < tag.len() && (tag[j] == b' ' || tag[j] == b'\t') {
                    j += 1;
                }
                if j < tag.len() && (tag[j] == b'"' || tag[j] == b'\'') {
                    let q = tag[j];
                    j += 1;
                    let s = j;
                    while j < tag.len() && tag[j] != q {
                        j += 1;
                    }
                    return Some(&tag[s..j.min(tag.len())]);
                }
            }
        }
        i += 1;
    }
    None
}

fn set_href(h: &[u8], base: &str) {
    unsafe {
        CUR_HREF = [0; 72];
        let mut k = 0usize;
        if h.starts_with(b"http") || h.starts_with(b"aster://") {
            for c in h {
                if k + 1 < 72 {
                    CUR_HREF[k] = *c;
                    k += 1;
                }
            }
            return;
        }
        // 相对地址 → 拼 base 的 scheme://host
        let bb = base.as_bytes();
        let mut host_end = 0usize;
        let mut slashes = 0usize;
        for (n, c) in bb.iter().enumerate() {
            if *c == b'/' {
                slashes += 1;
                if slashes == 3 {
                    host_end = n;
                    break;
                }
            }
        }
        let host = if host_end > 0 { &base[..host_end] } else { "" };
        for c in host.as_bytes() {
            if k + 1 < 72 {
                CUR_HREF[k] = *c;
                k += 1;
            }
        }
        if !h.starts_with(b"/") {
            if k + 1 < 72 {
                CUR_HREF[k] = b'/';
                k += 1;
            }
        }
        for c in h {
            if k + 1 < 72 {
                CUR_HREF[k] = *c;
                k += 1;
            }
        }
    }
}

pub fn parse(src: &[u8], base: &str) {
    unsafe {
        N = 0;
        TN = 0;
        CUR_CLOSED = true;
        CUR_W = 0;
        CUR_KIND = 0;
        CUR_INDENT = 0;
        CUR_HREF = [0; 72];
        IN_TITLE = false;
        SKIP = 0;
        IN_TBL = false;
        TCELL_OPEN = false;
        TSKIP_CELL = false;
        TRN = 0;
        TCN = 0;
        TROW_CELLS = 0;
        TNCOL = 0;
        TSTATS = [0; 3];
    }
    let mut i = 0usize;
    while i < src.len() {
        let b = src[i];
        if b == b'<' {
            if i + 3 < src.len() && src[i + 1] == b'!' && src[i + 2] == b'-' && src[i + 3] == b'-' {
                i += 4;
                while i + 2 < src.len() && !(src[i] == b'-' && src[i + 1] == b'-' && src[i + 2] == b'>') {
                    i += 1;
                }
                i = (i + 3).min(src.len());
                continue;
            }
            let mut j = i + 1;
            let close = j < src.len() && src[j] == b'/';
            if close {
                j += 1;
            }
            let s = j;
            while j < src.len() && src[j] != b'>' {
                j += 1;
            }
            let tag = &src[s..j];
            i = (j + 1).min(src.len());

            // 表格入口：先开缓冲，之后只认 tr/td/th
            if !close && tag_is(tag, b"table") {
                flush();
                tbl_begin();
                continue;
            }
            // 表格里：行/格/换行，其余标签一律不产生行
            if unsafe { IN_TBL } {
                if close && tag_is(tag, b"table") {
                    tbl_end();
                } else if tag_is(tag, b"tr") {
                    // 开闭都算换行：上一行有格子才真的往下走，空 <tr> 不占位
                    tbl_row();
                } else if !close && tag_is(tag, b"td") {
                    tbl_cell(false);
                } else if !close && tag_is(tag, b"th") {
                    tbl_cell(true);
                } else if tag_is(tag, b"br") || tag_is(tag, b"p") || tag_is(tag, b"div") {
                    tbl_space();
                } else if tag_is(tag, b"img") {
                    if let Some(alt) = attr(tag, b"alt") {
                        for &c in alt {
                            tbl_char(c as u16);
                        }
                    }
                }
                continue;
            }

            // script / style：整段丢掉
            if tag_is(tag, b"script") || tag_is(tag, b"style") {
                if !close {
                    let name: &[u8] = if tag_is(tag, b"script") { b"</script" } else { b"</style" };
                    while i + name.len() <= src.len() {
                        if &src[i..i + name.len()] == name {
                            while i < src.len() && src[i] != b'>' {
                                i += 1;
                            }
                            i = (i + 1).min(src.len());
                            break;
                        }
                        i += 1;
                    }
                }
                continue;
            }

            if close {
                if tag_is(tag, b"title") {
                    unsafe {
                        IN_TITLE = false;
                    }
                    continue;
                }
                if tag_is(tag, b"p") || tag_is(tag, b"h1") || tag_is(tag, b"h2") || tag_is(tag, b"h3") || tag_is(tag, b"hr") {
                    flush();
                    blank();
                } else if tag_is(tag, b"li") {
                    flush();
                    unsafe {
                        CUR_INDENT = 0;
                    }
                } else if tag_is(tag, b"a") || tag_is(tag, b"code") || tag_is(tag, b"pre") {
                    flush();
                    unsafe {
                        CUR_KIND = 0;
                        CUR_INDENT = 0;
                        CUR_HREF = [0; 72];
                    }
                }
                continue;
            }

            // 块级开始前先收行
            if tag_is(tag, b"p") || tag_is(tag, b"div") || tag_is(tag, b"h1") || tag_is(tag, b"h2")
                || tag_is(tag, b"h3") || tag_is(tag, b"li") || tag_is(tag, b"ul") || tag_is(tag, b"ol")
                || tag_is(tag, b"pre") || tag_is(tag, b"br") || tag_is(tag, b"hr") || tag_is(tag, b"body")
            {
                flush();
            }

            if tag_is(tag, b"title") {
                unsafe {
                    IN_TITLE = true;
                }
            } else if tag_is(tag, b"h1") {
                unsafe {
                    CUR_KIND = 1;
                    CUR_INDENT = 0;
                }
            } else if tag_is(tag, b"h2") {
                unsafe {
                    CUR_KIND = 2;
                    CUR_INDENT = 0;
                }
            } else if tag_is(tag, b"h3") {
                unsafe {
                    CUR_KIND = 3;
                    CUR_INDENT = 0;
                }
            } else if tag_is(tag, b"li") {
                unsafe {
                    CUR_KIND = 0;
                    CUR_INDENT = 4;
                }
                add_char(0x00B7, 2); // ·
                add_char(b' ' as u16, 1);
            } else if tag_is(tag, b"code") || tag_is(tag, b"pre") {
                unsafe {
                    CUR_KIND = 5;
                    CUR_INDENT = 4;
                }
            } else if tag_is(tag, b"a") {
                // 链接另起一行，行级样式（kind=4）才落得上；href 由下次 push_line 带进行里
                flush();
                unsafe {
                    CUR_KIND = 4;
                    CUR_INDENT = 0;
                    CUR_HREF = [0; 72];
                }
                if let Some(h) = attr(tag, b"href") {
                    set_href(h, base);
                }
            } else if tag_is(tag, b"hr") {
                rule();
            } else if tag_is(tag, b"img") {
                flush();
                unsafe {
                    CUR_KIND = 9;
                    CUR_INDENT = 0;
                    CUR_HREF = [0; 72];
                }
                if let Some(src) = attr(tag, b"src") {
                    set_href(src, base);
                }
                add_char(b'[' as u16, 1);
                add_char(b'i' as u16, 1);
                add_char(b'm' as u16, 1);
                add_char(b'g' as u16, 1);
                add_char(b']' as u16, 1);
                if let Some(alt) = attr(tag, b"alt") {
                    for &c in alt {
                        add_char(c as u16, 1);
                    }
                }
                unsafe {
                    CUR_KIND = 0;
                }
            }
            continue;
        }

        if b == b'\n' || b == b'\r' || b == b'\t' || b == b' ' {
            if unsafe { IN_TBL } {
                tbl_space();
                i += 1;
                continue;
            }
            add_space();
            i += 1;
            continue;
        }
        if b < 0x80 {
            if b == b'&' {
                let mut end = i + 1;
                while end < src.len() && end - i < 8 && src[end] != b';' {
                    end += 1;
                }
                if end < src.len() && src[end] == b';' {
                    let e = &src[i + 1..end];
                    let ch = match e {
                        b"amp" => Some('&'),
                        b"lt" => Some('<'),
                        b"gt" => Some('>'),
                        b"quot" => Some('"'),
                        b"nbsp" => Some(' '),
                        _ => None,
                    };
                    if let Some(c) = ch {
                        add_char(c as u16, 1);
                        i = end + 1;
                        continue;
                    }
                }
            }
            add_char(b as u16, 1);
            i += 1;
        } else {
            let start = i;
            let mut k = i + 1;
            while k < src.len() && src[k] & 0xC0 == 0x80 {
                k += 1;
            }
            if let Ok(s) = core::str::from_utf8(&src[start..k]) {
                if let Some(ch) = s.chars().next() {
                    add_char(ch as u32 as u16, 2);
                }
            }
            i = k
        }
    }
    flush();
}

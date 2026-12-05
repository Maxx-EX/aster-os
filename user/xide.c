/* user/xide.c —— 星语工作台（Xing Workbench）
 *
 * 星语的专用界面：语法高亮编辑、行号、实时检查、Ctrl+S 存成 AFS 里的 .xn。
 * 窗口里只有这一件事：把 .xn 写顺。编译仍然交给 tools/xingc.py（同一份语法）。
 *
 * 键位：可打印字符直接插入；Enter 换行；Backspace 删；
 *       ↑ ↓ 换行，← → 移列，Home/End 行首行尾；Ctrl+S 保存；Esc 退出。
 */
#include <aster/sys.h>

/* 窗口 syscall（与内核 exceptions.rs 一致；astsdk 的 aster_app.h 在另一个仓库，
 * 这里只用 sys.h，保证 aster-os 单独也能编） */
#define AST_WIN_CREATE 1070
#define AST_WIN_MAP 1071
#define AST_WIN_PRESENT 1072
#define AST_WIN_POLL 1073
#define AST_WIN_CLOSE 1074
#define AST_WIN_TEXT 1075
#define AST_WIN_TEXT_CLEAR 1076
#define AST_WIN_TEXT_RGB 1077

static inline int xide_open(const char *title, int w, int h) {
    if (ast_sys3(AST_WIN_CREATE, (long)title, w, h) < 0) return -1;
    long addr = ast_sys3(AST_WIN_MAP, 0, 0, 0);
    return addr > 0 ? 0 : -2;
}

static inline void xide_win_text_rgb(int x, int y, const char *s, unsigned int rgb) {
    ast_sys4(AST_WIN_TEXT_RGB, x, y, (long)s, (long)rgb);
}

#define WIN_W 704
#define WIN_H 458
#define LH 20
#define AW 10   /* UI 字体 ASCII 宽（内核 font_ui::UI_W = 10） */
#define TOP 78
#define LEFT 54
#define VIS_ROWS ((WIN_H - TOP - 62) / LH)
#define MAXBUF 4096

static unsigned int *fb;
static unsigned int W = WIN_W, H = WIN_H;

static char buf[MAXBUF];
static int blen = 0;
static int cur = 0;      /* 光标字节下标 */
static int scroll = 0;   /* 首个可见行 */
static int lang = 0;
static char open_path[80] = "";
static int open_len = 0;

static int ends_with(const char *s, const char *t) {
    int a = 0, b = 0;
    while (s[a]) a++;
    while (t[b]) b++;
    if (b > a) return 0;
    for (int i = 0; i < b; i++) if (s[a - b + i] != t[i]) return 0;
    return 1;
}     /* 0 Xing · 1 C · 2 C++ · 3 Rust · 4 ASM */
static char status[80] = "就绪";
static int status_ok = 1;

static const char *SAMPLE =
"// 星语 Xing · 一个文件就是一个应用\n"
"fn fib(n) {\n"
"    if n < 2 { return n; }\n"
"    return fib(n - 1) + fib(n - 2);\n"
"}\n"
"\n"
"fn main() {\n"
"    let a[10];\n"
"    let i = 0;\n"
"    for (i = 0; i < 10; i += 1) { a[i] = i * i; }\n"
"    let sum = 0;\n"
"    i = 0;\n"
"    while i < 10 {\n"
"        sum += a[i];\n"
"        i += 1;\n"
"    }\n"
"    print(\"平方和 = \", sum, \"\\n\");\n"
"    print(\"fib(7) = \", fib(7), \"\\n\");\n"
"    return 0;\n"
"}\n";

static const char *SAMPLE_C =
"// C sample, builds to native .asp\n"
"#include <aster/sys.h>\n"
"\n"
"int main(void) {\n"
"    const char *s = \"hello from C\\n\";\n"
"    ast_write(1, s, 14);\n"
"    return 0;\n"
"}\n";

static const char *SAMPLE_CPP =
"// C++ sample, same CRT, same .asp\n"
"class Greeter {\n"
"public:\n"
"    void hello() { puts(\"hello from C++\"); }\n"
"};\n"
"\n"
"int main() {\n"
"    Greeter g;\n"
"    g.hello();\n"
"    return 0;\n"
"}\n";

static const char *SAMPLE_RUST =
"// Rust sample: no_mangle extern C\n"
"#[no_mangle]\n"
"pub extern \"C\" fn main() -> i32 {\n"
"    let msg = \"hello from Rust\\n\";\n"
"    unsafe { ast_write(1, msg.as_ptr(), msg.len() as u32); }\n"
"    0\n"
"}\n";

static const char *SAMPLE_ASM =
"// AArch64 asm, entry main\n"
".text\n"
".global main\n"
"main:\n"
"    mov x0, #0\n"
"    ret\n";

static unsigned int mix(unsigned int a, unsigned int b, int k) {
    int ar = (a >> 16) & 0xff, ag = (a >> 8) & 0xff, ab = a & 0xff;
    int br = (b >> 16) & 0xff, bg = (b >> 8) & 0xff, bb = b & 0xff;
    int r = (ar * (255 - k) + br * k) / 255;
    int g = (ag * (255 - k) + bg * k) / 255;
    int c = (ab * (255 - k) + bb * k) / 255;
    return ((unsigned int)r << 16) | ((unsigned int)g << 8) | (unsigned int)c;
}

static void fill(int x, int y, int w, int h, unsigned int c) {
    for (int j = y; j < y + h; j++) {
        if (j < 0 || j >= (int)H) continue;
        for (int i = x; i < x + w; i++) {
            if (i < 0 || i >= (int)W) continue;
            fb[j * W + i] = c;
        }
    }
}

static void round_rect(int x, int y, int w, int h, int r, unsigned int c) {
    fill(x + r, y, w - 2 * r, h, c);
    fill(x, y + r, w, h - 2 * r, c);
    for (int dy = 0; dy < r; dy++) {
        for (int dx = 0; dx < r; dx++) {
            if (dx * dx + dy * dy <= r * r) {
                fill(x + r - dx, y + r - dy, 1, 1, c);
                fill(x + w - 1 - (r - dx), y + r - dy, 1, 1, c);
                fill(x + r - dx, y + h - 1 - (r - dy), 1, 1, c);
                fill(x + w - 1 - (r - dx), y + h - 1 - (r - dy), 1, 1, c);
            }
        }
    }
}

/* 估算字宽：ASCII 8，宽字符 16（与内核点阵一致） */
static int tw(const char *s, int n) {
    int w = 0;
    for (int i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c < 0x80) w += AW;           /* ASCII */
        else if (c < 0xC0) continue;     /* 续字节不占宽 */
        else w += 16;                    /* 宽字符（一个汉字一档） */
    }
    return w;
}

static int strw(const char *s) {
    int n = 0; while (s[n]) n++;
    return tw(s, n);
}

static const char *LNAME[5] = {"XING", "C", "C++", "RUST", "ASM"};
static const char *LPATH[5] = {"/xing.xn", "/main.c", "/app.cpp", "/lib.rs", "/boot.S"};

static const char *KW_XING[] = {"let", "fn", "return", "if", "else", "while", "for",
                                "print", "break", "continue", "true", "false", "do", "loop", 0};
static const char *KW_C[] = {"int", "char", "void", "long", "short", "unsigned", "signed",
                             "for", "while", "if", "else", "return", "struct", "typedef",
                             "const", "static", "sizeof", "break", "continue", "switch",
                             "case", "default", "enum", "do", 0};
static const char *KW_CPP[] = {"int", "char", "void", "long", "short", "unsigned", "signed",
                               "for", "while", "if", "else", "return", "struct", "typedef",
                               "const", "static", "sizeof", "break", "continue", "switch",
                               "case", "default", "enum", "do", "class", "public", "private",
                               "namespace", "template", "new", "delete", "using", "bool",
                               "auto", "nullptr", "true", "false", "try", "catch", "throw", 0};
static const char *KW_RUST[] = {"let", "fn", "mut", "pub", "struct", "enum", "impl", "trait",
                                "use", "mod", "match", "if", "else", "while", "for", "in",
                                "loop", "return", "break", "continue", "const", "static",
                                "self", "Self", "true", "false", "as", "where", "ref", "move", 0};
static const char *KW_ASM[] = {"mov", "ldr", "str", "add", "sub", "b", "bl", "ret", "push",
                               "pop", "cmp", "beq", "bne", "adr", "adrp", "ldp", "stp",
                               "svc", "text", "global", "section", "align", 0};

static const char **kw_tab(int l) {
    if (l == 1) return KW_C;
    if (l == 2) return KW_CPP;
    if (l == 3) return KW_RUST;
    if (l == 4) return KW_ASM;
    return KW_XING;
}

static int is_kw(const char *s, int n) {
    const char **KW = kw_tab(lang);
    for (int i = 0; KW[i]; i++) {
        int k = 0;
        while (KW[i][k]) k++;
        if (k == n) {
            int same = 1;
            for (int j = 0; j < n; j++) if (KW[i][j] != s[j]) { same = 0; break; }
            if (same) return 1;
        }
    }
    return 0;
}

static int is_digitc(char c) { return c >= '0' && c <= '9'; }
static int is_idc(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || is_digitc(c) || c == '_';
}
static int is_opc(char c) {
    return c == '+' || c == '-' || c == '*' || c == '/' || c == '%' || c == '=' ||
           c == '<' || c == '>' || c == '!' || c == '&' || c == '|' || c == '[' ||
           c == ']' || c == '(' || c == ')' || c == '{' || c == '}' || c == ',' ||
           c == ';';
}

/* 一行着色：逐个 token 画，返回该行画到的宽度 */
static void draw_code(int x, int y, const char *line, int n) {
    int i = 0;
    while (i < n) {
        char c = line[i];
        if (c == ' ' || c == '\t') {
            x += (c == '\t') ? AW * 4 : AW;
            i++;
            continue;
        }
        if ((c == '/' && i + 1 < n && line[i + 1] == '/') ||
            (lang == 0 && c == '#') || (lang == 4 && c == ';')) {
            char tmp[96];
            int k = 0;
            while (i < n && k < 95) tmp[k++] = line[i++];
            tmp[k] = 0;
            xide_win_text_rgb(x, y, tmp, 0x5b6674);
            return;
        }
        if (c == '"') {
            int j = i + 1;
            while (j < n && line[j] != '"') {
                if (line[j] == '\\' && j + 1 < n) j++;
                j++;
            }
            if (j < n) j++;
            char tmp[96];
            int k = 0;
            for (int q = i; q < j && k < 95; q++) tmp[k++] = line[q];
            tmp[k] = 0;
            xide_win_text_rgb(x, y, tmp, 0x9ad17a);
            x += tw(tmp, k);
            i = j;
            continue;
        }
        if (is_digitc(c)) {
            int j = i;
            while (j < n && is_digitc(line[j])) j++;
            char tmp[32];
            int k = 0;
            for (int q = i; q < j && k < 31; q++) tmp[k++] = line[q];
            tmp[k] = 0;
            xide_win_text_rgb(x, y, tmp, 0x7fb0ff);
            x += tw(tmp, k);
            i = j;
            continue;
        }
        if (is_idc(c) && !is_digitc(c)) {
            int j = i;
            while (j < n && is_idc(line[j])) j++;
            int n2 = j - i;
            int kw = is_kw(line + i, n2);
            int fn = (!kw && j < n && line[j] == '(');
            char tmp[48];
            int k = 0;
            for (int q = i; q < j && k < 47; q++) tmp[k++] = line[q];
            tmp[k] = 0;
            unsigned int col = kw ? 0xff8f6b : (fn ? 0x74c0fc : 0xe6edf3);
            xide_win_text_rgb(x, y, tmp, col);
            x += tw(tmp, k);
            i = j;
            continue;
        }
        if (is_opc(c)) {
            char tmp[2] = {c, 0};
            xide_win_text_rgb(x, y, tmp, 0xd6a4ff);
            x += AW;
            i++;
            continue;
        }
        char tmp[2] = {c, 0};
        xide_win_text_rgb(x, y, tmp, 0x8b949e);
        x += AW;
        i++;
    }
}

static int line_start(int ln) {
    int p = 0, l = 0;
    while (p < blen) {
        if (l == ln) return p;
        if (buf[p] == '\n') l++;
        p++;
    }
    return (l == ln) ? p : -1;
}

static int line_len(int ln) {
    int p = line_start(ln);
    if (p < 0) return 0;
    int q = p;
    while (q < blen && buf[q] != '\n') q++;
    return q - p;
}

static int n_lines(void) {
    int n = 1;
    for (int i = 0; i < blen; i++) if (buf[i] == '\n') n++;
    return n;
}

static void cursor_line_col(int *ln, int *col) {
    int l = 0, c = 0;
    for (int i = 0; i < cur; i++) {
        if (buf[i] == '\n') { l++; c = 0; } else c++;
    }
    *ln = l;
    *col = c;
}

/* 检查：引号/括号配平、行宽；状态栏一句人话 */
static void check_src(void) {
    int in_str = 0, depth = 0;
    for (int i = 0; i < blen; i++) {
        char c = buf[i];
        if (in_str) {
            if (c == '\\') { i++; continue; }
            if (c == '"') in_str = 0;
            continue;
        }
        if (c == '"') { in_str = 1; continue; }
        if (c == '/' && i + 1 < blen && buf[i + 1] == '/') {
            while (i < blen && buf[i] != '\n') i++;
            continue;
        }
        if (c == '{' || c == '(' || c == '[') depth++;
        if (c == '}' || c == ')' || c == ']') depth--;
        if (depth < 0) {
            status_ok = 0;
            for (int k = 0; k < 60; k++) status[k] = 0;
            status[0] = '!'; status[1] = ' ';
            status[2] = 'b'; status[3] = 'r'; status[4] = 'a'; status[5] = 'c';
            status[6] = 'e'; status[7] = 't'; status[8] = ' ';
            status[9] = 'm'; status[10] = 'i'; status[11] = 's'; status[12] = 'm';
            status[13] = 'a'; status[14] = 't'; status[15] = 'c'; status[16] = 'h';
            return;
        }
    }
    status_ok = (in_str == 0 && depth == 0);
    const char *m = in_str ? "! 字符串没闭合" : (depth ? "! 括号没配平" : "✓ 语法配平");
    int k = 0;
    while (m[k] && k < 79) { status[k] = m[k]; k++; }
    status[k] = 0;
}

static void paint(void) {
    ast_sys1(AST_WIN_TEXT_CLEAR, 0);   /* 每帧重排：不清会叠字 */
    for (int y = 0; y < (int)H; y++) {
        fill(0, y, W, 1, mix(0x14161b, 0x0b0d11, y * 255 / (int)(H - 1)));
    }
    /* 顶部 */
    fill(0, 0, W, 58, 0x161a21);
    fill(0, 57, W, 1, 0x262c36);
    const char *T = "Aster 工作台";
    xide_win_text_rgb(20, 10, T, 0xe6edf3);
    int tx = 20 + strw(T) + 12;
    for (int l = 0; l < 5; l++) {
        int w = strw(LNAME[l]) + 18;
        if (w < 38) w = 38;
        unsigned int bg = (l == lang) ? 0x24405e : 0x1a2028;
        unsigned int fg = (l == lang) ? 0x9ecbff : 0x5b6674;
        round_rect(tx, 8, w, 20, 6, bg);
        xide_win_text_rgb(tx + 9, 12, LNAME[l], fg);
        tx += w + 5;
    }
    const char *F = open_len > 0 ? open_path : LPATH[lang];
    xide_win_text_rgb(W - 20 - strw(F), 12, F, 0x6b7684);
    const char *K = "Ctrl+L 换语言 · Ctrl+S 保存 · Esc 退出";
    xide_win_text_rgb(20, 36, K, 0x6b7684);
    const char *HINT = lang == 0 ? "数组 · for · 短路" : lang == 4 ? "AArch64 · 裸入口" : "CRT 统一 · 原生 .asp";
    xide_win_text_rgb(W - 20 - strw(HINT), 36, HINT, 0x4b545f);

    /* 代码面板 */
    round_rect(12, 66, W - 24, H - 130, 10, 0x12151b);
    fill(12 + 10, 66, W - 44, 1, 0x232a34);

    int n = n_lines();
    int cl = 0, cc = 0;
    cursor_line_col(&cl, &cc);
    if (cl < scroll) scroll = cl;
    if (cl >= scroll + VIS_ROWS) scroll = cl - VIS_ROWS + 1;
    if (scroll < 0) scroll = 0;

    int y = TOP;
    for (int i = scroll; i < n && i < scroll + VIS_ROWS; i++) {
        char num[8];
        int v = i + 1, k = 0;
        char rev[8];
        int rn = 0;
        do { rev[rn++] = (char)('0' + v % 10); v /= 10; } while (v);
        while (rn) num[k++] = rev[--rn];
        num[k] = 0;
        xide_win_text_rgb(24, y, num, 0x4b545f);
        if (i == cl) {
            fill(LEFT - 6, y - 2, W - 34 - (LEFT - 6), LH, 0x1a2028);
            fill(LEFT - 12, y - 2, 3, LH, 0x74c0fc);
        }
        int p = line_start(i);
        int len = line_len(i);
        if (p >= 0) draw_code(LEFT, y, buf + p, len);
        y += LH;
    }

    /* 光标 */
    if (cl >= scroll && cl < scroll + VIS_ROWS) {
        int cx = LEFT + cc * AW;
        int cy = TOP + (cl - scroll) * LH;
        fill(cx, cy - 2, 2, LH - 4, 0x74c0fc);
    }

    /* 底部状态 */
    fill(0, H - 52, W, 1, 0x262c36);
    unsigned int scol = status_ok ? 0x58d68d : 0xff7a6b;
    round_rect(16, H - 40, strw(status) + 14, 22, 6, 0x171c24);
    xide_win_text_rgb(23, H - 35, status, scol);
    char info[64];
    int k = 0;
    info[k++] = 'L';
    int v = cl + 1;
    char rev[8];
    int rn = 0;
    do { rev[rn++] = (char)('0' + v % 10); v /= 10; } while (v);
    while (rn) info[k++] = rev[--rn];
    info[k++] = ' ';
    info[k++] = 'C';
    v = cc + 1; rn = 0;
    do { rev[rn++] = (char)('0' + v % 10); v /= 10; } while (v);
    while (rn) info[k++] = rev[--rn];
    info[k++] = 0;
    const char *V = "Aster 1.0.2   ";
    int vw = strw(V);
    xide_win_text_rgb(W - 20 - strw(info) - vw, H - 35, V, 0x4b545f);
    xide_win_text_rgb(W - 20 - strw(info), H - 35, info, 0x8b949e);

    ast_sys3(AST_WIN_PRESENT, 0, 0, 0);
}

static void insert(int at, char c) {
    if (blen >= MAXBUF - 1) return;
    for (int i = blen; i > at; i--) buf[i] = buf[i - 1];
    buf[at] = c;
    blen++;
    cur = at + 1;
}

static void erase(int at) {
    if (at <= 0 || blen <= 0) return;
    for (int i = at - 1; i < blen - 1; i++) buf[i] = buf[i + 1];
    blen--;
    cur = at - 1;
}

static void set_status(const char *m, int ok) {
    int k = 0;
    while (m[k] && k < 79) { status[k] = m[k]; k++; }
    status[k] = 0;
    status_ok = ok;
}

static void load_lang(int l) {
    lang = l;
    blen = 0; cur = 0; scroll = 0;
    const char *path = open_len > 0 ? open_path : LPATH[l];
    const char *sp = l == 1 ? SAMPLE_C : l == 2 ? SAMPLE_CPP : l == 3 ? SAMPLE_RUST : l == 4 ? SAMPLE_ASM : SAMPLE;
    long fd = ast_open(path, 0);
    if (fd >= 0) {
        long n = ast_read((int)fd, buf, MAXBUF - 1);
        ast_close((int)fd);
        if (n > 0) { blen = (int)n; buf[blen] = 0; set_status("✓ 已载入", 1); return; }
    }
    int k = 0;
    while (sp[k] && k < MAXBUF - 1) { buf[k] = sp[k]; k++; }
    blen = k; buf[blen] = 0;
    set_status("✓ 模板", 1);
}

static void save(void) {
    long fd = ast_open(open_len > 0 ? open_path : LPATH[lang], 1);
    if (fd < 0) { set_status("! 没有 AsterFS，存不了", 0); return; }
    ast_write((int)fd, buf, (unsigned)blen);
    ast_close((int)fd);
    set_status("✓ 已保存", 1);
}

int main(void) {
    if (xide_open("Aster 工作台", WIN_W, WIN_H) != 0) return 1;
    fb = (unsigned int *)ast_sys3(AST_WIN_MAP, 0, 0, 0);
    W = WIN_W;
    H = WIN_H;

    /* 从文件管理器双击进来时带路径：按扩展名选语言 */
    open_len = (int)ast_exec_arg(open_path, sizeof(open_path));
    if (open_len < 0) open_len = 0;
    int init_lang = 0;
    if (open_len > 0) {
        if (ends_with(open_path, ".c")) init_lang = 1;
        else if (ends_with(open_path, ".cpp")) init_lang = 2;
        else if (ends_with(open_path, ".rs")) init_lang = 3;
        else if (ends_with(open_path, ".S") || ends_with(open_path, ".s")) init_lang = 4;
    }
    load_lang(init_lang);
    if (blen <= 0) {
        int k = 0;
        while (SAMPLE[k] && k < MAXBUF - 1) { buf[k] = SAMPLE[k]; k++; }
        blen = k;
    }
    cur = 0;   /* 从第一行开始看，不是一上来就贴在末尾 */
    check_src();
    paint();

    int ev[3];
    while (1) {
        long r = ast_sys3(AST_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) break;
        if (r == 1 && ev[0] == 1) {
            int c = ev[1];
            int cl = 0, cc = 0;
            cursor_line_col(&cl, &cc);
            if (c == 0x1B) break;
            else if (c == 0x08 || c == 0x7F) { if (cur > 0) erase(cur); }
            else if (c == '\n') insert(cur, '\n');
            else if (c == 0x09) { insert(cur, ' '); insert(cur, ' '); insert(cur, ' '); insert(cur, ' '); }
            else if (c == 0x13) { save(); }
            else if (c == 0x0C) { open_len = 0; load_lang((lang + 1) % 5); }
            else if (c == 0x90 || c == 0x91) {
                int tgt = (c == 0x90) ? cl - 1 : cl + 1;
                if (tgt >= 0 && tgt < n_lines()) {
                    int p2 = line_start(tgt);
                    int l2 = line_len(tgt);
                    cur = p2 + (cc < l2 ? cc : l2);
                }
            }
            else if (c == 0x92) {
                /* ←：左移一列 */
                int p = line_start(cl);
                int target = p + cc - 1;
                if (target >= p) cur = target;
                set_status("←", 1);
            } else if (c == 0x93) {
                /* →：右移一列 */
                int p = line_start(cl);
                int len = line_len(cl);
                if (cc < len) cur = p + cc + 1;
                set_status("→", 1);
            } else if (c == 0x94) {
                cur = line_start(cl);
                set_status("Home", 1);
            } else if (c == 0x95) {
                cur = line_start(cl) + line_len(cl);
                set_status("End", 1);
            } else if (c >= 32 && c < 127) {
                char ch = (char)c;
                insert(cur, ch);
            }
            check_src();
            paint();
        }
        ast_sleep(14);
    }
    ast_sys1(AST_WIN_CLOSE, 0);
    return 0;
}

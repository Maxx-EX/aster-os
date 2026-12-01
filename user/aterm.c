/* Aster 内置应用：aterm —— 跑在应用窗口里的终端（P5-6c）
 *
 * 为什么不直接把 ash 塞进应用窗：ash 用的是 read(fd=0) 那套 tty 语义，
 * 而应用窗拿到的是 1073 事件流。这里做一个**应用窗原生**的小 shell：
 * 自带行缓冲、滚动输出，命令直接调内核接口（目录、文件、系统信息）。
 *
 * 命令：help / ls / cat <文件> / echo <字> / mem / clear / exit
 * 交互：打字即输入，回车执行，退格删字。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

/* P6-9：从 320×200 的小窗扩成 640×390 的真终端（帧缓冲 1 MiB / 256 页） */
#define WIN_W 640
#define WIN_H 390
#define ROWS 20
#define COLS 76
#define SYS_WIN_CREATE 1070
/* 640×390 的帧缓冲已经是 1 MiB，内核侧按 256 页铺 */
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_CLOSE 1074
#define SYS_WIN_TEXT 1075
#define SYS_WIN_TEXT_CLEAR 1076

static unsigned int *fb;
static char lines[ROWS][COLS + 2];
static int nline = 0;
static char in[COLS + 2];
static int inl = 0;

static void px(int x, int y, unsigned int c) {
    if (x >= 0 && x < WIN_W && y >= 0 && y < WIN_H) {
        fb[y * WIN_W + x] = c;
    }
}

static void rect(int x, int y, int w, int h, unsigned int c) {
    for (int j = y; j < y + h; j++) {
        for (int i = x; i < x + w; i++) {
            px(i, j, c);
        }
    }
}

static void text_at(int x, int y, const char *s) {
    ast_sys3(SYS_WIN_TEXT, x, y, (long)s);
}

static int eqs(const char *a, const char *b) {
    while (*a && *b) {
        if (*a != *b) {
            return 0;
        }
        a++;
        b++;
    }
    return *a == 0 && *b == 0;
}

static int starts(const char *s, const char *p) {
    while (*p) {
        if (*s != *p) {
            return 0;
        }
        s++;
        p++;
    }
    return 1;
}

/* 往滚动缓冲追一行（超宽截断，超出 ROWS 整体上移） */
static void out(const char *s) {
    if (nline >= ROWS) {
        for (int i = 1; i < ROWS; i++) {
            for (int k = 0; k <= COLS; k++) {
                lines[i - 1][k] = lines[i][k];
            }
        }
        nline = ROWS - 1;
    }
    int n = 0;
    while (s[n] && n < COLS) {
        lines[nline][n] = s[n];
        n++;
    }
    lines[nline][n] = 0;
    nline++;
}

static void out2(const char *a, const char *b) {
    char t[COLS + 2];
    int n = 0;
    while (*a && n < COLS) {
        t[n++] = *a++;
    }
    while (*b && n < COLS) {
        t[n++] = *b++;
    }
    t[n] = 0;
    out(t);
}

static void paint(void) {
    rect(0, 0, WIN_W, WIN_H, 0x0c0f14);
    for (int x = 0; x < WIN_W; x++) {
        px(x, 0, 0x2a3140);
    }
    ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
    for (int i = 0; i < nline; i++) {
        text_at(8, 6 + i * 18, lines[i]);
    }
    char pbuf[COLS + 6];
    int n = 0;
    pbuf[n++] = 'A';
    pbuf[n++] = '>';
    pbuf[n++] = ' ';
    for (int k = 0; k < inl && n < COLS + 4; k++) {
        pbuf[n++] = in[k];
    }
    pbuf[n++] = '_';
    pbuf[n] = 0;
    text_at(8, 6 + nline * 18, pbuf);
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
}

/* ---- 命令 ---- */
static void cmd_ls(void) {
    long fd = ast_open("/", 0);
    if (fd < 0) {
        out("ls: 打不开根目录");
        return;
    }
    unsigned char buf[32 * 16];
    int n, cnt = 0;
    char row[COLS + 2];
    int rl = 0;
    row[0] = 0;
    while ((n = (int)ast_sys3(SYS_READDIR, fd, (long)buf, sizeof(buf))) > 0) {
        int per = n / 32;
        for (int i = 0; i < per; i++) {
            unsigned char *e = buf + i * 32;
            int nl = e[6] | (e[7] << 8);
            if (nl <= 0 || nl > 24) {
                continue;
            }
            if (nl > 7 && e[8] == 'k' && e[9] == 'e' && e[10] == 'r' && e[11] == 'n' &&
                e[12] == 'e' && e[13] == 'l' && e[14] == '.') {
                continue;
            }
            if (rl + nl + 1 > COLS) {
                row[rl] = 0;
                out(row);
                rl = 0;
            }
            if (rl > 0) {
                row[rl++] = ' ';
            }
            for (int k = 0; k < nl; k++) {
                row[rl++] = (char)e[8 + k];
            }
            cnt++;
        }
    }
    ast_sys1(SYS_CLOSE, fd);
    if (rl > 0) {
        row[rl] = 0;
        out(row);
    }
    char t[20];
    int m = 0;
    t[m++] = '(';
    if (cnt == 0) {
        t[m++] = '0';
    } else {
        char d[8];
        int dn = 0, v = cnt;
        while (v > 0) {
            d[dn++] = (char)('0' + v % 10);
            v /= 10;
        }
        for (int k = dn - 1; k >= 0; k--) {
            t[m++] = d[k];
        }
    }
    t[m++] = ')';
    t[m] = 0;
    out(t);
}


/* apps：把根目录里 .asp 应用包挑出来——用户态自己读目录，不靠内核 shell */
static void cmd_apps(void) {
    long fd = ast_open("/", 0);
    if (fd < 0) {
        out("apps: 打不开根目录");
        return;
    }
    unsigned char buf[32 * 16];
    int n, cnt = 0;
    char row[COLS + 2];
    int rl = 0;
    row[0] = 0;
    out("AFS 里的应用包（launch 由内核 shell 拉起）：");
    while ((n = (int)ast_sys3(SYS_READDIR, fd, (long)buf, sizeof(buf))) > 0) {
        int per = n / 32;
        for (int i = 0; i < per; i++) {
            unsigned char *e = buf + i * 32;
            int nl = e[6] | (e[7] << 8);
            if (nl < 5 || nl > 24) {
                continue;
            }
            if (!(e[8 + nl - 4] == '.' && e[8 + nl - 3] == 'a' && e[8 + nl - 2] == 's' &&
                  e[8 + nl - 1] == 'p')) {
                continue;
            }
            if (rl + nl + 1 > COLS) {
                row[rl] = 0;
                out(row);
                rl = 0;
            }
            if (rl > 0) {
                row[rl++] = ' ';
            }
            for (int k = 0; k < nl; k++) {
                row[rl++] = (char)e[8 + k];
            }
            cnt++;
        }
    }
    ast_sys1(SYS_CLOSE, fd);
    if (rl > 0) {
        row[rl] = 0;
        out(row);
    }
    if (cnt == 0) {
        out("(0 个，镜像里应该带 helloapp/afiles/appdemo/aterm)");
    }
}

static void cmd_cat(const char *name) {
    long fd = ast_open(name, 0);
    if (fd < 0) {
        out2("cat: 打不开 ", name);
        return;
    }
    char buf[2048];
    long n = ast_sys3(SYS_READ, fd, (long)buf, sizeof(buf));
    ast_sys1(SYS_CLOSE, fd);
    if (n <= 0) {
        out2("cat: 空的或读不到 ", name);
        return;
    }
    char row[COLS + 2];
    int rl = 0;
    for (long i = 0; i < n; i++) {
        char c = buf[i];
        if (c == '\n' || rl >= COLS) {
            row[rl] = 0;
            out(row);
            rl = 0;
            if (c == '\n') {
                continue;
            }
        }
        row[rl++] = c;
    }
    if (rl > 0) {
        row[rl] = 0;
        out(row);
    }
}


static int has(const char *s, const char *k) {
    if (!*k) {
        return 1;
    }
    for (const char *p = s; *p; p++) {
        const char *a = p, *b = k;
        while (*a && *b && *a == *b) {
            a++;
            b++;
        }
        if (!*b) {
            return 1;
        }
    }
    return 0;
}

/* 读文件、按关键字过滤（空 = 全要），最多显示 max 行；末尾给命中数 */
static void grep_file(const char *path, const char *kw, int max) {
    long fd = ast_open(path, 0);
    if (fd < 0) {
        out2("打不开 ", path);
        return;
    }
    char buf[512];
    char row[COLS + 2];
    int rl = 0, shown = 0, hit = 0;
    long n;
    while ((n = ast_sys3(SYS_READ, fd, (long)buf, sizeof(buf))) > 0) {
        for (long i = 0; i < n; i++) {
            char c = buf[i];
            if (c == '\n') {
                row[rl] = 0;
                if (rl > 0 && has(row, kw)) {
                    hit++;
                    if (shown < max) {
                        out(row);
                        shown++;
                    }
                }
                rl = 0;
            } else if (rl < COLS) {
                row[rl++] = c;
            }
        }
    }
    ast_sys1(SYS_CLOSE, fd);
    if (rl > 0) {
        row[rl] = 0;
        if (has(row, kw)) {
            hit++;
            if (shown < max) {
                out(row);
            }
        }
    }
    char t[32];
    int m = 0;
    /* "命中 28 · 显示 10"：中文交给内核文字层，数字自己拼 */
    const char *p1 = "命中 ";
    for (const char *q = p1; *q; q++) {
        t[m++] = *q;
    }
    if (hit == 0) {
        t[m++] = '0';
    } else {
        char d[8];
        int dn = 0, v = hit;
        while (v > 0) {
            d[dn++] = (char)('0' + v % 10);
            v /= 10;
        }
        for (int k = dn - 1; k >= 0; k--) {
            t[m++] = d[k];
        }
    }
    const char *p2 = " · 显示 ";
    for (const char *q = p2; *q; q++) {
        t[m++] = *q;
    }
    {
        char d[8];
        int dn = 0, v = shown;
        if (v == 0) {
            d[dn++] = '0';
        }
        while (v > 0) {
            d[dn++] = (char)('0' + v % 10);
            v /= 10;
        }
        for (int k = dn - 1; k >= 0; k--) {
            t[m++] = d[k];
        }
    }
    t[m] = 0;
    out(t);
}

static void run(const char *s) {
    while (*s == ' ') {
        s++;
    }
    if (!*s) {
        return;
    }
    out2("A> ", s);
    if (eqs(s, "help")) {
        out("aterm 内置命令：");
        out("  ls            列 AsterFS 根目录");
        out("  cat <文件>    读一个文件");
        out("  echo <字>     原样打印");
        out("  mem           内存与帧缓冲");
        out("  formats       支持的 21 种格式（读 /formats.txt）");
        out("  pkg [词]      包索引 310 个（读 /pkgs.txt，可过滤）");
        out("  apps          列出 AFS 里的 .asp 应用包");
        out("  clear         清屏");
        out("  exit          关窗退出");
        out("ash 还在桌面终端窗口（真 tty + fork/exec）");
        return;
    }
    if (eqs(s, "ls")) {
        cmd_ls();
        return;
    }
    if (eqs(s, "clear")) {
        nline = 0;
        return;
    }
    if (eqs(s, "exit") || eqs(s, "quit")) {
        ast_sys1(SYS_WIN_CLOSE, 0);
        ast_sys1(SYS_EXIT, 0);
        return;
    }
    if (eqs(s, "apps")) {
        cmd_apps();
        return;
    }
    if (eqs(s, "formats")) {
        out("Aster 支持的格式（/formats.txt）：");
        grep_file("/formats.txt", "", 10);
        return;
    }
    if (starts(s, "pkg")) {
        const char *kw = s + 3;
        while (*kw == ' ') {
            kw++;
        }
        if (*kw) {
            out2("按关键字查包 ", kw);
        } else {
            out("包索引（/pkgs.txt，敲 pkg <词> 过滤）：");
        }
        grep_file("/pkgs.txt", kw, 8);
        return;
    }
    if (starts(s, "cat ")) {
        cmd_cat(s + 4);
        return;
    }
    if (starts(s, "echo ")) {
        out(s + 5);
        return;
    }
    if (eqs(s, "mem")) {
        out("帧缓冲 1 MiB · 应用窗 640x390");
        out("物理页池 32768 页（128 MiB）");
        return;
    }
    out2("aterm: 没有这个命令 ", s);
}

int main(void) {
    long win = ast_sys3(SYS_WIN_CREATE, (long)"终端 · aterm", WIN_W, WIN_H);
    if (win < 0) {
        printf("aterm: 开窗失败 %ld\n", win);
        return 1;
    }
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);
    if (addr <= 0) {
        printf("aterm: 帧缓冲映射失败 %ld\n", addr);
        ast_sys1(SYS_WIN_CLOSE, 0);
        return 1;
    }
    fb = (unsigned int *)addr;
    out("Aster aterm · 应用窗里的终端");
    out("敲 help 看命令，exit 退出");
    paint();

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break;
        }
        if (r == 1 && ev[0] == 1) {
            int c = ev[1];
            if (c == '\r' || c == '\n') {
                in[inl] = 0;
                run(in);
                inl = 0;
                in[0] = 0;
            } else if (c == 8 || c == 127) {
                if (inl > 0) {
                    in[--inl] = 0;
                }
            } else if (c >= 32 && c < 127 && inl < COLS) {
                in[inl++] = (char)c;
                in[inl] = 0;
            }
            paint();
        }
        ast_sys1(SYS_SLEEP, 8);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}

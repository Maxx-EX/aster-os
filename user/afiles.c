/* Aster 内置应用：文件管理器（P5-6）——用 C 写的独立 ELF
 *
 * 走 P5-5 的应用框架：1070 开窗 / 1071 帧缓冲 / 1072 present /
 * 1073 取事件 / 1075 登记文字（由内核 UI 字体绘制）/ 1076 清文字层 /
 * 1074 关窗。文件通过 56 openat + 61 readdir 读 AFS 目录。
 *
 * 交互：点行选中、j/k 上下、Enter 看信息、滚动条随选中走、q 退出。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 320
#define WIN_H 200
#define SYS_WIN_CREATE 1070
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_TEXT 1075
#define SYS_WIN_TEXT_CLEAR 1076
#define SYS_WIN_CLOSE 1074

#define MAXENT 64
#define ROW_H 20
#define LIST_Y 26
#define VIS 7

static unsigned int *fb;
static char names[MAXENT][25];
static unsigned short types[MAXENT];
static int count = 0;
static int sel = 0;
static int top = 0;
static int last_row = -1;

static int ends_xn(const char *s) {
    int n = 0;
    while (s[n]) n++;
    return n > 3 && s[n-3] == '.' && s[n-2] == 'x' && s[n-1] == 'n';
}

/* 双击/回车打开：.xn 交给工作台，别的 .asp 直接跑 */
static void open_selected(void) {
    if (sel < 0 || sel >= count) return;
    char *nm = names[sel];
    if (ends_xn(nm)) {
        ast_execve_args("/xide", nm);
    } else {
        int n = 0; while (nm[n]) n++;
        if (n > 4 && nm[n-4] == '.' && nm[n-3] == 'a' && nm[n-2] == 's' && nm[n-1] == 'p') {
            ast_execve(nm);
        }
    }
}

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

/* 读 AFS 根目录，最多 MAXENT 项 */
static int load_dir(void) {
    long fd = ast_open("/", 0);
    if (fd < 0) {
        return -1;
    }
    unsigned char buf[32 * 32];
    int n;
    while (count < MAXENT && (n = (int)ast_sys3(SYS_READDIR, fd, (long)buf, sizeof(buf))) > 0) {
        int per = n / 32;
        for (int i = 0; i < per && count < MAXENT; i++) {
            unsigned char *e = buf + i * 32;
            int nl = e[6] | (e[7] << 8);
            if (nl <= 0 || nl > 24) {
                continue;
            }
            for (int k = 0; k < nl; k++) {
                names[count][k] = (char)e[8 + k];
            }
            names[count][nl] = 0;
            if ((nl == 1 && names[count][0] == '.') ||
                (nl == 2 && names[count][0] == '.' && names[count][1] == '.')) {
                continue;
            }
            types[count] = (unsigned short)(e[4] | (e[5] << 8));
            // 内核镜像分段（kernel.0 … kernel.N）是系统的，不给用户在列表里看见
            if (nl > 7 && names[count][0] == 'k' && names[count][1] == 'e' &&
                names[count][2] == 'r' && names[count][3] == 'n' &&
                names[count][4] == 'e' && names[count][5] == 'l' &&
                names[count][6] == '.') {
                continue;
            }
            count++;
        }
    }
    ast_sys1(SYS_CLOSE, fd);
    return count;
}

static void paint(void) {
    // 底色
    rect(0, 0, WIN_W, WIN_H, 0x11151b);
    // 顶部渐变条
    for (int x = 0; x < WIN_W; x++) {
        int t = x * 255 / WIN_W;
        unsigned int r = (unsigned int)(0x30 + t / 4);
        unsigned int g = (unsigned int)(0x58 + t / 6);
        unsigned int b = (unsigned int)(0xb8 + t / 4);
        for (int y = 0; y < 16; y++) {
            px(x, y, (r << 16) | (g << 8) | b);
        }
    }
    ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
    text_at(8, 1, "/  AFS 根目录");

    // 列表
    int shown = count - top;
    if (shown > VIS) {
        shown = VIS;
    }
    for (int i = 0; i < shown; i++) {
        int idx = top + i;
        int y = LIST_Y + i * ROW_H;
        unsigned int bg = idx == sel ? 0x22304a : (i % 2 ? 0x141a22 : 0x11151b);
        rect(8, y, WIN_W - 20, ROW_H - 2, bg);
        if (idx == sel) {
            rect(8, y, 3, ROW_H - 2, 0x3d7eff);
        }
        // 类型色点：目录蓝、普通文件绿、其它灰
        unsigned int dot = types[idx] == 2 ? 0x5dd39e : (types[idx] == 1 ? 0x3d7eff : 0x6b7280);
        rect(14, y + 5, 8, 8, dot);
        text_at(28, y + 2, names[idx]);
    }

    // 滚动条
    if (count > VIS) {
        int track_h = VIS * ROW_H - 4;
        rect(WIN_W - 10, LIST_Y, 3, track_h, 0x20242c);
        int th = track_h * VIS / count;
        if (th < 12) {
            th = 12;
        }
        int ty = LIST_Y + (track_h - th) * top / (count - VIS);
        rect(WIN_W - 10, ty, 3, th, 0x3d7eff);
    }

    // 底部状态
    rect(0, WIN_H - 22, WIN_W, 22, 0x191c22);
    char line[64];
    int len = 0;
    // 简单十进制：count / sel+1
    char num[8];
    int nl = 0;
    int v = count;
    if (v == 0) {
        num[nl++] = '0';
    }
    while (v > 0) {
        num[nl++] = (char)('0' + v % 10);
        v /= 10;
    }
    for (int k = nl - 1; k >= 0; k--) {
        line[len++] = num[k];
    }
    const char *p = " 项  ·  ";
    for (const char *q = p; *q; q++) {
        line[len++] = *q;
    }
    v = sel + 1;
    nl = 0;
    while (v > 0) {
        num[nl++] = (char)('0' + v % 10);
        v /= 10;
    }
    for (int k = nl - 1; k >= 0; k--) {
        line[len++] = num[k];
    }
    line[len++] = '/';
    v = count > 0 ? count : 1;
    nl = 0;
    while (v > 0) {
        num[nl++] = (char)('0' + v % 10);
        v /= 10;
    }
    for (int k = nl - 1; k >= 0; k--) {
        line[len++] = num[k];
    }
    const char *q2 = "  j/k Enter q退";
    for (const char *q = q2; *q; q++) {
        line[len++] = *q;
    }
    line[len] = 0;
    text_at(8, WIN_H - 18, line);

    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
}

static void set_sel(int s) {
    if (s < 0) {
        s = 0;
    }
    if (s > count - 1) {
        s = count - 1;
    }
    sel = s;
    if (sel < top) {
        top = sel;
    }
    if (sel >= top + VIS) {
        top = sel - VIS + 1;
    }
}

int main(void) {
    long win = ast_sys3(SYS_WIN_CREATE, (long)"文件 · AFS", WIN_W, WIN_H);
    if (win < 0) {
        printf("files: 开窗失败 %ld\n", win);
        return 1;
    }
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);
    if (addr <= 0) {
        printf("files: 帧缓冲映射失败 %ld\n", addr);
        ast_sys1(SYS_WIN_CLOSE, 0);
        return 1;
    }
    fb = (unsigned int *)addr;
    if (load_dir() < 0) {
        printf("files: 打不开根目录\n");
    }
    printf("files: %d 个条目\n", count);
    paint();

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break;
        }
        if (r == 1) {
            if (ev[0] == 2) {
                int row = (ev[2] - LIST_Y) / ROW_H;
                if (row >= 0 && row < VIS) {
                    int idx = top + row;
                    if (idx == last_row) { open_selected(); }
                    else { last_row = idx; set_sel(idx); }
                }
                paint();
            } else if (ev[0] == 1) {
                if (ev[1] == 'q' || ev[1] == 27) {
                    break;
                } else if (ev[1] == 'j') {
                    set_sel(sel + 1);
                    paint();
                } else if (ev[1] == 'k') {
                    set_sel(sel - 1);
                    paint();
                } else if (ev[1] == '\n' || ev[1] == '\r') {
                    open_selected();
                    paint();
                }
            }
        }
        ast_sys1(SYS_SLEEP, 12);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}

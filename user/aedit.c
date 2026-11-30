/* Aster 内置应用：文本编辑器 aedit（P5-6b / P5-6e）
 *
 * 13 行 × 34 显示列的单页编辑器，文件是 AFS 上的 /mynote.txt。
 * 所有文字都交给内核文字层画（1075/1076），所以中文直接可用。
 *
 * P5-6e 改了三处：
 *   1. 输入按 UTF-8 组合：首字节 0xE4 这种先存进 pending，凑齐 3 字节再插一个字，
 *      不再出现"中文只剩第一个乱码字节"。
 *   2. 列宽按显示列算：ASCII 1 格、汉字 2 格，光标竖线按显示宽定位。
 *   3. 排版：行距 13px，行号右对齐，当前行淡高亮 + 蓝色光标柱，状态栏带编码。
 *
 * 交互：直接打字 / 退格 / 回车换行 / Ctrl+S 存盘 / q 退出。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 320
#define WIN_H 200
#define ROWS 12
#define COLS 34
#define LH 14

#define SYS_WIN_CREATE 1070
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_TEXT 1075
#define SYS_WIN_TEXT_CLEAR 1076
#define SYS_WIN_CLOSE 1074

static unsigned int *fb;
/* 每行存 UTF-8 字节，留余量给多字节字符 */
static char text[ROWS][COLS * 3 + 4];
static int cy = 0, cx = 0;   /* cx 是字节偏移，不是显示列 */
static int dirty = 0;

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

static void tput(int x, int y, const char *s) {
    ast_sys3(SYS_WIN_TEXT, x, y, (long)s);
}

static int slen(const char *s) {
    int n = 0;
    while (s[n]) {
        n++;
    }
    return n;
}

/* UTF-8 首字节 → 该字符字节数（非法/ASCII 都返回 1） */
static int ulen(unsigned char c) {
    if (c < 0x80) {
        return 1;
    }
    if ((c & 0xE0) == 0xC0) {
        return 2;
    }
    if ((c & 0xF0) == 0xE0) {
        return 3;
    }
    if ((c & 0xF8) == 0xF0) {
        return 4;
    }
    return 1;
}

/* 前 n 字节占多少显示列：ASCII 1，汉字 2 */
static int colw(const char *s, int n) {
    int w = 0, i = 0;
    while (i < n && s[i]) {
        int l = ulen((unsigned char)s[i]);
        if (i + l > n) {
            break;
        }
        w += (l == 1) ? 1 : 2;
        i += l;
    }
    return w;
}

/* 从字节位置 p 往前退一个完整字符，返回新位置 */
static int prev_char(const char *s, int p) {
    if (p <= 0) {
        return 0;
    }
    int i = p - 1;
    while (i > 0 && ((unsigned char)s[i] & 0xC0) == 0x80) {
        i--;
    }
    return i;
}

/* 读 /mynote.txt 到 text[][]，按行切（保留 UTF-8 原字节） */
static void load(void) {
    long fd = ast_open("/mynote.txt", 0);
    if (fd < 0) {
        return;
    }
    char buf[1024];
    long n = ast_sys3(SYS_READ, fd, (long)buf, sizeof(buf));
    ast_sys1(SYS_CLOSE, fd);
    if (n <= 0) {
        return;
    }
    int r = 0, c = 0;
    for (long i = 0; i < n && r < ROWS; i++) {
        if (buf[i] == '\n') {
            r++;
            c = 0;
            continue;
        }
        if (c < COLS * 3) {
            text[r][c++] = buf[i];
        }
    }
    cy = r < ROWS ? r : ROWS - 1;
    cx = slen(text[cy]);
}

static void save(void) {
    long fd = ast_open("/mynote.txt", 1);
    if (fd < 0) {
        tput(8, WIN_H - 14, "存不了：/mynote.txt 打不开");
        ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
        return;
    }
    char out[ROWS * (COLS * 3 + 4)];
    int n = 0;
    int last = 0;
    for (int r = 0; r < ROWS; r++) {
        if (slen(text[r]) > 0) {
            last = r;
        }
    }
    for (int r = 0; r <= last; r++) {
        int l = slen(text[r]);
        for (int c = 0; c < l; c++) {
            out[n++] = text[r][c];
        }
        out[n++] = '\n';
    }
    long w = ast_sys3(SYS_WRITE, fd, (long)out, n);
    ast_sys1(SYS_CLOSE, fd);
    printf("aedit: 存 %d 字节 → %ld\n", n, w);
    dirty = 0;
}

static int cursor_x(void) {
    return 32 + colw(text[cy], cx) * 8;
}

static void paint(void) {
    // 纸面 + 左侧行号槽
    rect(0, 0, WIN_W, WIN_H, 0x14171c);
    rect(0, 0, 30, WIN_H - 18, 0x191d23);
    rect(30, 0, 1, WIN_H - 18, 0x2a2f36);
    // 当前行
    int y = 5 + cy * LH;
    rect(31, y - 2, WIN_W - 33, LH + 1, 0x1f2530);
    rect(31, y - 2, 2, LH + 1, 0x5b99ff);
    ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
    // 行号（两位右对齐）
    static char num[8];
    for (int r = 0; r < ROWS; r++) {
        int v = r + 1;
        int k = 0;
        if (v >= 10) {
            num[k++] = (char)('0' + v / 10);
        }
        num[k++] = (char)('0' + v % 10);
        num[k] = 0;
        tput(v >= 10 ? 4 : 10, 5 + r * LH, num);
        tput(32, 5 + r * LH, text[r]);
    }
    // 光标柱
    if (cy < ROWS) {
        rect(cursor_x(), 5 + cy * LH - 1, 2, LH - 1, 0x5b99ff);
    }
    // 状态栏
    rect(0, WIN_H - 18, WIN_W, 18, 0x101317);
    rect(0, WIN_H - 18, WIN_W, 1, 0x2a2f36);
    char st[32];
    int k2 = 0;
    const char *p1 = "/mynote.txt  L";
    for (const char *q = p1; *q; q++) {
        st[k2++] = *q;
    }
    int v = cy + 1;
    st[k2++] = (char)('0' + v / 10);
    st[k2++] = (char)('0' + v % 10);
    st[k2++] = dirty ? '*' : 'o';
    st[k2] = 0;
    tput(8, WIN_H - 14, st);
    tput(200, WIN_H - 14, "^S 存  q 退");
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
}

/* 在光标处插入一段字节（UTF-8 完整字符） */
static void insert_bytes(const char *b, int len) {
    int l = slen(text[cy]);
    if (l + len >= COLS * 3 + 3) {
        return;
    }
    if (colw(text[cy], l) + (len == 1 ? 1 : 2) > COLS) {
        return;
    }
    for (int i = l; i >= cx; i--) {
        text[cy][i + len] = text[cy][i];
    }
    for (int i = 0; i < len; i++) {
        text[cy][cx + i] = b[i];
    }
    cx += len;
    dirty = 1;
}

int main(void) {
    long win = ast_sys3(SYS_WIN_CREATE, (long)"编辑器 · mynote.txt", WIN_W, WIN_H);
    if (win < 0) {
        printf("aedit: 开窗失败 %ld\n", win);
        return 1;
    }
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);
    if (addr <= 0) {
        printf("aedit: 帧缓冲映射失败 %ld\n", addr);
        ast_sys1(SYS_WIN_CLOSE, 0);
        return 1;
    }
    fb = (unsigned int *)addr;
    load();
    paint();

    char pend[4];
    int pn = 0, plen = 0;

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break;
        }
        if (r == 1 && ev[0] == 1) {
            int c = ev[1];
            if (pn > 0) {
                // 正在收一个多字节字符的后续字节
                if ((c & 0xC0) == 0x80) {
                    pend[pn++] = (char)c;
                    if (pn == plen) {
                        insert_bytes(pend, pn);
                        pn = 0;
                        plen = 0;
                        paint();
                    }
                    ast_sys1(SYS_SLEEP, 12);
                    continue;
                }
                pn = 0;
                plen = 0;
            }
            if (c == 'q' || c == 27) {
                break;
            } else if (c == 19) {            // Ctrl+S
                save();
                paint();
            } else if (c == '\n' || c == '\r') {
                if (cy < ROWS - 1) {
                    cy++;
                    cx = 0;
                    dirty = 1;
                }
                paint();
            } else if (c == 8 || c == 127) {  // 退格（按完整字符删）
                if (cx > 0) {
                    int s = prev_char(text[cy], cx);
                    int l = slen(text[cy]);
                    int d = cx - s;
                    for (int i = s; i + d <= l; i++) {
                        text[cy][i] = text[cy][i + d];
                    }
                    cx = s;
                    dirty = 1;
                } else if (cy > 0) {
                    cy--;
                    cx = slen(text[cy]);
                    dirty = 1;
                }
                paint();
            } else if (c >= 32 && c < 127) {
                char b = (char)c;
                insert_bytes(&b, 1);
                paint();
            } else if (c >= 0xC0 && c < 0x100) {
                // 多字节字符开头（汉字首字节 0xE4 之类）
                pend[0] = (char)c;
                plen = ulen((unsigned char)c);
                pn = 1;
                if (plen == 1) {              // 非法首字节，放弃
                    pn = 0;
                    plen = 0;
                }
            }
        } else if (r == 1 && ev[0] == 2) {
            int row = (ev[2] - 5) / LH;
            if (row >= 0 && row < ROWS) {
                cy = row;
                cx = slen(text[cy]);
                paint();
            }
        }
        ast_sys1(SYS_SLEEP, 12);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}

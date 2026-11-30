/* Aster 内置应用：文本编辑器 aedit（P5-6b）
 *
 * 15 行 × 40 列的单页编辑器，文件是 AFS 上的 /mynote.txt。
 * 所有文字都交给内核文字层画（1075/1076），所以中文直接可用。
 * 交互：直接打字 / 退格 / 回车换行 / Ctrl+S 存盘 / q 退出。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 320
#define WIN_H 200
#define ROWS 15
#define COLS 40

#define SYS_WIN_CREATE 1070
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_TEXT 1075
#define SYS_WIN_TEXT_CLEAR 1076
#define SYS_WIN_CLOSE 1074

static unsigned int *fb;
static char text[ROWS][COLS + 3];
static int cy = 0, cx = 0;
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

/* 读 /mynote.txt 到 text[][]，按行切 */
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
        if (c < COLS) {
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
    char out[ROWS * (COLS + 3)];
    int n = 0;
    for (int r = 0; r < ROWS; r++) {
        int l = slen(text[r]);
        // 尾随空行不写，保持文件紧凑
        int last = r;
        for (int k = ROWS - 1; k >= 0; k--) {
            if (slen(text[k]) > 0) {
                last = k;
                break;
            }
        }
        if (r > last) {
            break;
        }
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

static void paint(void) {
    // 纸张底色 + 左侧行号灰条
    rect(0, 0, WIN_W, WIN_H, 0x14171c);
    rect(0, 0, 26, WIN_H, 0x191d23);
    rect(26, 0, 1, WIN_H, 0x2a2f36);
    // 光标行高亮
    if (cy < ROWS) {
        int y = 6 + cy * 12;
        rect(27, y - 2, WIN_W - 30, 13, 0x1f2530);
        rect(27, y - 2, 2, 13, 0x5b99ff);
    }
    ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
    // 行号 + 文本
    static char num[8];
    for (int r = 0; r < ROWS; r++) {
        int v = r + 1;
        int k = 0;
        if (v >= 10) {
            num[k++] = (char)('0' + v / 10);
        }
        num[k++] = (char)('0' + v % 10);
        num[k] = 0;
        tput(4, 6 + r * 12, num);
        tput(32, 6 + r * 12, text[r]);
    }
    // 状态条
    char st[40];
    int k2 = 0;
    const char *p1 = "/mynote.txt   L";
    for (const char *q = p1; *q; q++) {
        st[k2++] = *q;
    }
    int v = cy + 1;
    st[k2++] = (char)('0' + v / 10);
    st[k2++] = (char)('0' + v % 10);
    st[k2++] = ' ';
    st[k2++] = ' ';
    st[k2++] = dirty ? '*' : '.';
    st[k2++] = ' ';
    st[k2++] = ' ';
    const char *p2 = "^S 存  q 退";
    for (const char *q = p2; *q; q++) {
        st[k2++] = *q;
    }
    st[k2] = 0;
    tput(8, WIN_H - 13, st);
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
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

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break;
        }
        if (r == 1 && ev[0] == 1) {
            int c = ev[1];
            if (c == 'q' || c == 27) {
                break;
            } else if (c == 19) {           // Ctrl+S
                save();
                paint();
            } else if (c == '\n' || c == '\r') {
                if (cy < ROWS - 1) {
                    cy++;
                    cx = 0;
                    dirty = 1;
                }
                paint();
            } else if (c == 8 || c == 127) {  // 退格
                if (cx > 0) {
                    int l = slen(text[cy]);
                    for (int i = cx - 1; i < l - 1; i++) {
                        text[cy][i] = text[cy][i + 1];
                    }
                    text[cy][l - 1] = 0;
                    cx--;
                    dirty = 1;
                } else if (cy > 0) {
                    cy--;
                    cx = slen(text[cy]);
                    dirty = 1;
                }
                paint();
            } else if (c >= 32 && c < 127) {
                int l = slen(text[cy]);
                if (l < COLS) {
                    for (int i = l; i >= cx; i--) {
                        text[cy][i + 1] = text[cy][i];
                    }
                    text[cy][cx] = (char)c;
                    if (cx < COLS) {
                        cx++;
                    }
                    dirty = 1;
                }
                paint();
            }
        } else if (r == 1 && ev[0] == 2) {
            // 点击：把光标放到点中的行
            int row = (ev[2] - 6) / 12;
            if (row >= 0 && row < ROWS) {
                cy = row;
                int l = slen(text[cy]);
                cx = l;
                paint();
            }
        }
        ast_sys1(SYS_SLEEP, 12);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}

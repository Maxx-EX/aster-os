/* Aster 应用框架 demo（P5-5）：一个 320×200 的用户态窗口，自己画、自己收事件
 *
 * 一个 app 一个 ELF：开窗（1070）→ 拿帧缓冲（1071）→ 画 → present（1072）
 * → 轮询事件（1073：1 键盘 / 2 点击 / 3 关闭）→ 用完关窗（1074）。
 * 帧缓冲是内核铺好的 64 页 RW 内存，直接写 XRGB 就上屏。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 320
#define WIN_H 200
#define SYS_WIN_CREATE 1070
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_CLOSE 1074

static unsigned int *fb;
static long win;
static int col = 0;

static const unsigned int PAL[6] = {0x3d7eff, 0x5dd39e, 0xe2705f, 0xf5c451, 0xa06cff, 0xf2f4f7};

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

static void frame(int x, int y, int w, int h, unsigned int c) {
    for (int i = x; i < x + w; i++) {
        px(i, y, c);
        px(i, y + h - 1, c);
    }
    for (int j = y; j < y + h; j++) {
        px(x, j, c);
        px(x + w - 1, j, c);
    }
}

/* 首屏：深底 + 顶部渐变带 + 底部调色板 + 中间画区边框 */
static void paint_base(void) {
    for (int y = 0; y < WIN_H; y++) {
        for (int x = 0; x < WIN_W; x++) {
            fb[y * WIN_W + x] = 0x11151b;
        }
    }
    for (int x = 0; x < WIN_W; x++) {
        for (int y = 0; y < 18; y++) {
            int t = x * 255 / WIN_W;
            unsigned int r = (unsigned int)(0x30 + t / 4);
            unsigned int g = (unsigned int)(0x50 + t / 6);
            unsigned int b = (unsigned int)(0xb0 + t / 3);
            fb[y * WIN_W + x] = (r << 16) | (g << 8) | b;
        }
    }
    for (int k = 0; k < 6; k++) {
        rect(10 + k * 30, WIN_H - 26, 24, 16, PAL[k]);
    }
    frame(8, 26, WIN_W - 16, WIN_H - 60, 0x2e333a);
}

static void put(int x, int y, int w, int h, unsigned int c) {
    rect(x, y, w, h, c);
    /* 描一圈亮边，点击的方块在深底上更清楚 */
    frame(x - 1, y - 1, w + 2, h + 2, 0xf2f4f7);
}

int main(void) {
    win = ast_sys3(SYS_WIN_CREATE, (long)"迷你画板 · EL0", WIN_W, WIN_H);
    if (win < 0) {
        printf("appdemo: 开窗失败 %ld（可能已经有别的 app 占着）\n", win);
        return 1;
    }
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);
    if (addr <= 0) {
        printf("appdemo: 帧缓冲映射失败 %ld\n", addr);
        ast_sys1(SYS_WIN_CLOSE, 0);
        return 1;
    }
    fb = (unsigned int *)addr;
    paint_base();
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
    printf("appdemo: 窗口已开，点画区落方块，按 q 退出\n");

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break; // 桌面点了红点：内核已经关窗，准备走
        }
        if (r == 1) {
            if (ev[0] == 2) {
                col = (col + 1) % 6;
                put((int)ev[1] - 11, (int)ev[2] - 11, 22, 22, PAL[col]);

                ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
            } else if (ev[0] == 1 && (ev[1] == 'q' || ev[1] == 27)) {
                break;
            } else if (ev[0] == 1 && ev[1] == 'a') {
                // 键盘也能落块：验证 ELF 真收键事件
                col = (col + 1) % 6;
                put(24 + col * 46, 40, 22, 22, PAL[col]);
                ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
            }
        }
        ast_sys1(SYS_SLEEP, 12);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    printf("appdemo: 退出\n");
    return 0;
}

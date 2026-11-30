/* Aster 应用 SDK 示例：Hello 窗口
 *
 * 这是给「想用 C 给 Aster 写程序的人」看的第一个文件：
 *   1. 1070 开窗（给标题和大小）
 *   2. 1071 拿到帧缓冲（256 KiB 的 ARGB 像素数组，直接往里写）
 *   3. 1072 present 上屏
 *   4. 1073 取事件（1 键盘 / 2 点击 / 3 关闭），点哪儿就在哪儿画个圆
 *   5. 1075 往内核文字层登记一行字（用系统 UI 字体，程序不用自带字模）
 *
 * 编：make 会调用 aarch64-linux-gnu-gcc + ld，产出一个静态 ELF
 * 打：tools/mkapp.py 把它裹成 .asp 应用包
 * 跑：镜像里的 AFS 上 shell 里 `apps` 看包、`launch hello` 开跑
 */
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 240
#define WIN_H 150
#define SYS_WIN_CREATE 1070
#define SYS_WIN_MAP 1071
#define SYS_WIN_PRESENT 1072
#define SYS_WIN_POLL 1073
#define SYS_WIN_TEXT 1075
#define SYS_WIN_TEXT_CLEAR 1076
#define SYS_WIN_CLOSE 1074

static unsigned int *fb;
static int dots = 0;
static void text_at(int x, int y, const char *s);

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

static void disc(int cx, int cy, int r, unsigned int c) {
    for (int j = -r; j <= r; j++) {
        for (int i = -r; i <= r; i++) {
            if (i * i + j * j <= r * r) {
                px(cx + i, cy + j, c);
            }
        }
    }
}

static void paint(void) {
    // 竖向渐变底
    for (int y = 0; y < WIN_H; y++) {
        int t = y * 255 / WIN_H;
        unsigned int r = (unsigned int)(0x14 + t / 8);
        unsigned int g = (unsigned int)(0x18 + t / 5);
        unsigned int b = (unsigned int)(0x24 + t / 3);
        for (int x = 0; x < WIN_W; x++) {
            px(x, y, (r << 16) | (g << 8) | b);
        }
    }
    ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
    text_at(14, 16, "Hello, Aster!");
    text_at(14, WIN_H - 34, "点一下窗口 · q 退出");
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
}

static void text_at(int x, int y, const char *s) {
    ast_sys3(SYS_WIN_TEXT, x, y, (long)s);
}

int main(void) {
    long win = ast_sys3(SYS_WIN_CREATE, (long)"Hello · 示例", WIN_W, WIN_H);
    if (win < 0) {
        printf("hello: 开窗失败 %ld\n", win);
        return 1;
    }
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);
    if (addr <= 0) {
        printf("hello: 帧缓冲映射失败 %ld\n", addr);
        ast_sys1(SYS_WIN_CLOSE, 0);
        return 1;
    }
    fb = (unsigned int *)addr;
    paint();

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) {
            break;
        }
        if (r == 1) {
            if (ev[0] == 2) {
                // 点击：在落点画一个 14 半径的圆，颜色随次数换
                static const unsigned int pal[6] = {
                    0x5b99ff, 0x46c46a, 0xd9a441, 0xf2686a, 0xa97bff, 0x2fd0d0
                };
                // 重画渐变 → 落圆 → 重画文字（顺序不能反，否则圆被盖掉）
                for (int y = 0; y < WIN_H; y++) {
                    int t = y * 255 / WIN_H;
                    unsigned int rr = (unsigned int)(0x14 + t / 8);
                    unsigned int g = (unsigned int)(0x18 + t / 5);
                    unsigned int b = (unsigned int)(0x24 + t / 3);
                    for (int x = 0; x < WIN_W; x++) {
                        px(x, y, (rr << 16) | (g << 8) | b);
                    }
                }
                disc(ev[1], ev[2], 14, pal[dots % 6]);
                dots++;
                ast_sys1(SYS_WIN_TEXT_CLEAR, 0);
                text_at(14, 16, "Hello, Aster!");
                text_at(14, WIN_H - 34, "点一下窗口 · q 退出");
                ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);
            } else if (ev[0] == 1) {
                if (ev[1] == 'q' || ev[1] == 27) {
                    break;
                }
            } else if (ev[0] == 3) {
                break;
            }
        }
        ast_sys1(SYS_SLEEP, 12);
    }
    printf("hello: 点了 %d 下，退出\n", dots);
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}

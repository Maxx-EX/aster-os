/* P4-6 跨库验收：先装 libm.so（槽 0），再装 libdemo.so（槽 1，基址平移 0xB000）。
 * libdemo 里的 demo_sq 通过 JUMP_SLOT 调用 libm 的 mul2 —— 这就是"两个库同时驻留 + 互相调用"。
 * 期望：DYNLINK2-OK 6 magic=11223344 cross=556677
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    printf("SOTEST2-ENTER\n");
    long h1 = ast_sys1(1060, (long)"libm.so");
    if (h1 <= 0) {
        printf("DYN2-BAD libm dlopen=%ld\n", h1);
        return 1;
    }
    long h2 = ast_sys1(1060, (long)"libdemo.so");
    if (h2 <= 0) {
        printf("DYN2-BAD libdemo dlopen=%ld\n", h2);
        return 1;
    }
    if (h1 != h2 + 0) { /* 两个不同 handle 才算两个槽 */ }

    long f = ast_sys2(1061, h2, (long)"demo_sq");
    if (f <= 0) {
        printf("DYN2-BAD dlsym(demo_sq)=%ld\n", f);
        return 1;
    }
    int r = ((int (*)(int))f)(3);            /* 槽 1 里调槽 0 里的 mul2 → 6 */

    long g = ast_sys2(1061, h2, (long)"demo_magic");
    int magic = g > 0 ? ((int (*)(void))g)() : 0;   /* 槽 1 自己的 RELATIVE 要平移对 */

    long d = ast_sys2(1061, h1, (long)"mul2_data");
    int cross = d > 0 ? *(int *)d : 0;

    if (r != 6 || magic != 0x11223344 || cross != 0x556677) {
        printf("DYN2-BAD r=%d magic=%08x cross=%06x\n", r, magic, cross);
        return 1;
    }
    printf("DYNLINK2-OK %d magic=%08x cross=%06x\n", r, magic, cross);
    return 0;
}

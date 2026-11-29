/* P4-6 四槽 + dlclose 验收：
 * 1) 装 libm(槽0)、libdemo(槽1)、libm 再装一份(槽2)、libdemo 再装一份(槽3) → 四槽满
 * 2) 第五个装不上（应返回负值）
 * 3) dlclose(handle 2) 释放槽 1，再装 libdemo 应回到槽 1
 * 4) 跨库调用仍 6
 * 期望：DLCLOSE-OK 6 again=6 free=2 weak=-2
 */
#include <aster/stdio.h>
#include <aster/sys.h>

static long soh(const char *p) { return ast_sys1(1060, (long)p); }

int main(void) {
    long h1 = soh("libm.so");
    long h2 = soh("libdemo.so");
    long h3 = soh("libm.so");
    long h4 = soh("libdemo.so");
    printf("SOTEST3 handles %ld %ld %ld %ld\n", h1, h2, h3, h4);
    if (h1 <= 0 || h2 <= 0 || h3 <= 0 || h4 <= 0) {
        printf("DLCLOSE-BAD 四槽没装满 %ld %ld %ld %ld\n", h1, h2, h3, h4);
        return 1;
    }
    /* 第五个必须装不上 */
    long h5 = soh("libm.so");
    if (h5 > 0) {
        printf("DLCLOSE-BAD 槽满了还能装 h5=%ld\n", h5);
        return 1;
    }

    long f = ast_sys2(1061, h2, (long)"demo_sq");
    int r = f > 0 ? ((int (*)(int))f)(3) : -1;

    long nf = ast_sys1(1062, h2);      /* dlclose 槽 1 */
    printf("SOTEST3 dlclose(2) → %ld\n", nf);
    if (nf < 0) {
        printf("DLCLOSE-BAD dlclose=%ld\n", nf);
        return 1;
    }
    /* handle 2 现在应失效 */
    long dead = ast_sys2(1061, h2, (long)"demo_magic");
    if (dead > 0) {
        printf("DLCLOSE-BAD 卸掉的 handle 还能 dlsym %ld\n", dead);
        return 1;
    }
    /* 再装一次，应复用槽 1 */
    long again = soh("libdemo.so");
    long af = ast_sys2(1061, again, (long)"demo_sq");
    int r2 = af > 0 ? ((int (*)(int))af)(3) : -1;

    if (r != 6 || r2 != 6) {
        printf("DLCLOSE-BAD r=%d r2=%d\n", r, r2);
        return 1;
    }
    printf("DLCLOSE-OK %d again=%d free=%ld weak=%ld\n", r, r2, nf, h5);
    return 0;
}

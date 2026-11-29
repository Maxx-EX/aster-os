/* P4-6：ld-aster.so 自检（EL0 里跑用户态链接器模块）
 * 期望：LD-SO-OK 1d07
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    long h = ast_sys1(1060, (long)"ld-aster.so");
    if (h <= 0) {
        printf("LDSO-BAD dlopen=%ld\n", h);
        return 1;
    }
    long f = ast_sys2(1061, h, (long)"ld_selfcheck");
    if (f <= 0) {
        printf("LDSO-BAD dlsym=%ld\n", f);
        return 1;
    }
    int v = ((int (*)(void))f)();
    if (v != 0x1D07) {
        printf("LDSO-BAD ret=%x\n", v);
        return 1;
    }
    printf("LD-SO-OK %x\n", v);
    return 0;
}

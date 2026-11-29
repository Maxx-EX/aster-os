/* P4-6 收口验收：重定位搬进 EL0 的 ld-aster.so
 *
 * 内核只做 stage（摊字节）/ map（铺页 + 拷段）/ protect（收 RO+X）。
 * ELF 解析、RELATIVE、GLOB_DAT、JUMP_SLOT、导出登记全在 ld-aster.so 里跑。
 *
 * 期望：EL0LINK-OK reloc=... sq=6 magic=556677
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    long h = ast_sys1(1060, (long)"ld-aster.so");
    if (h <= 0) {
        printf("EL0LINK-BAD dlopen=%ld\n", h);
        return 1;
    }
    long fl = ast_sys2(1061, h, (long)"ld_load");
    long ff = ast_sys2(1061, h, (long)"ld_find");
    long fu = ast_sys2(1061, h, (long)"ld_unmap");
    if (fl <= 0 || ff <= 0 || fu <= 0) {
        printf("EL0LINK-BAD dlsym=%ld/%ld/%ld\n", fl, ff, fu);
        return 1;
    }
    int (*ld_load)(int, const char *) = (int (*)(int, const char *))fl;
    long (*ld_find)(const char *) = (long (*)(const char *))ff;
    long (*ld_unmap)(int) = (long (*)(int))fu;

    int r1 = ld_load(1, "libm.so");
    printf("SOTEST4 ld_load(1, libm) → %d\n", r1);
    if (r1 < 0) {
        printf("EL0LINK-BAD libm r=%d\n", r1);
        return 1;
    }
    long md = ld_find("mul2_data");
    if (md <= 0) {
        printf("EL0LINK-BAD mul2_data=%lx\n", md);
        return 1;
    }
    int magic = *(int *)md;

    int r2 = ld_load(2, "libdemo.so");
    printf("SOTEST4 ld_load(2, libdemo) → %d\n", r2);
    if (r2 <= 0) {
        printf("EL0LINK-BAD libdemo r=%d\n", r2);
        return 1;
    }
    long p = ld_find("demo_sq");
    if (p <= 0) {
        printf("EL0LINK-BAD demo_sq=%lx\n", p);
        return 1;
    }
    int sq = ((int (*)(int))p)(3);
    if (sq != 6) {
        printf("EL0LINK-BAD sq=%d\n", sq);
        return 1;
    }
    /* 用户态卸载：还页 + 清这张表 */
    long n = ld_unmap(2);
    long dead = ld_find("demo_sq");
    if (dead != 0) {
        printf("EL0LINK-BAD 卸掉后还能找到 %lx\n", dead);
        return 1;
    }
    printf("EL0LINK-OK reloc=%d/%d sq=%d magic=%x free=%ld weak=%ld\n", r1, r2, sq, magic, n,
           dead);
    return 0;
}

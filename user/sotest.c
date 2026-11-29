/* P4-6 动态链接验收：dlopen 装 .so → dlsym 取符号 → 真调用
 * 期望打印：DYNLINK-OK 5
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    printf("SOTEST-ENTER\n");
    long h = ast_sys1(1060, (long)"libdemo.so");
    if (h <= 0) {
        printf("SOTEST-BAD dlopen=%ld\n", h);
        return 1;
    }
    long f = ast_sys2(1061, h, (long)"demo_add");
    if (f <= 0) {
        printf("SOTEST-BAD dlsym=%ld\n", f);
        return 1;
    }
    int (*add)(int, int) = (int (*)(int, int))f;
    int r = add(2, 3);
    if (r != 5) {
        printf("SOTEST-BAD demo_add=%d\n", r);
        return 1;
    }
    long m = ast_sys2(1061, h, (long)"demo_magic");
    int magic = 0;
    if (m > 0) {
        magic = ((int (*)(void))m)();
    }
    if (magic != 0x11223344) {
        printf("SOTEST-BAD magic=%08x\n", magic);
        return 1;
    }
    printf("DYNLINK-OK %d magic=%08x\n", r, magic);
    return 0;
}

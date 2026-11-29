/* dlmain — 动态链接的主程序（P4-6）
 * 只链 start.o + 自己 + libast.so；不链静态 libc（-pie 要求全部 PIC）。
 * 输出走 AsterLibc 的 header-only sys 包装，不依赖 .a。
 */
#include <aster/sys.h>

extern int ast_add(int, int);
extern int ast_mul(int, int);
extern int ast_tab_check(void);
extern const char *ast_who(void);

/* 导出给 libast.so 用（GLOB_DAT / JUMP_SLOT 的目标） */
int ast_global = 7;
int ast_callback(void) { return 42; }

static void puts_(const char *s, unsigned long n) { ast_write(1, s, n); }
#define PUTS(s) puts_((s), sizeof(s) - 1)

int main(void) {
    int a = ast_add(20, 22);      /* 跨库调用：走 PLT → R_AARCH64_JUMP_SLOT */
    int b = ast_mul(6, 7);        /* 同上 */
    int t = ast_tab_check();      /* 库内部函数指针表：R_AARCH64_RELATIVE */
    const char *w = ast_who();    /* GOT 取地址：R_AARCH64_GLOB_DAT */

    PUTS("DYN-APP ");
    puts_(w, 9);                 /* 库名由 .so 返回，长度固定 9 */
    PUTS(" add=");
    PUTS(a == 42 ? (const char *)"42" : (const char *)"NO");
    PUTS(" mul=");
    PUTS(b == 42 ? (const char *)"42" : (const char *)"NO");
    PUTS(" tab=");
    PUTS(t ? (const char *)"ok" : (const char *)"NO");
    PUTS("\n");

    if (a == 42 && b == 42 && t) {
        PUTS("DYN-OK ld-aster.so: load + RELATIVE/GLOB_DAT/JUMP_SLOT all ok\n");
        return 0;
    }
    PUTS("DYN-BAD\n");
    return 1;
}

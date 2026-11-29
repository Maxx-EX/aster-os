/* libast.so — Aster 的第一个共享库（P4-6 用）
 * 固定装载在 0x44425000（代码段）/ 0x44428000（数据段），由内核 ld-aster 装载。
 * tab[] 是函数指针数组：链接器会为它生成 R_AARCH64_RELATIVE。
 */
static int add2(int a, int b) { return a + b; }
static int mul2(int a, int b) { return a * b; }

/* 指向“可被外部覆盖”的全局函数 → 链接器要发重定位（RELATIVE/GLOB_DAT），
 * 不能像 static 函数那样直接把地址写死 */
int ast_add(int a, int b);
int ast_mul(int a, int b);

/* 放 .data：需要重定位才能指向正确地址 */
static int (*tab[2])(int, int) = { ast_add, ast_mul };

__attribute__((visibility("default"))) int ast_add(int a, int b) { return add2(a, b); }
__attribute__((visibility("default"))) int ast_mul(int a, int b) { return mul2(a, b); }

/* 这两个符号由主程序提供：库对它们的引用会变成
 *   ast_global   → R_AARCH64_GLOB_DAT
 *   ast_callback → R_AARCH64_JUMP_SLOT（走 PLT）
 */
extern int ast_global;
extern int ast_callback(void);

__attribute__((visibility("default"))) int ast_tab_check(void) {
    return tab[0](20, 22) == 42
        && tab[1](6, 7) == 42
        && ast_global == 7
        && ast_callback() == 42;
}

__attribute__((visibility("default"))) const char *ast_who(void) {
    return "libast.so";
}

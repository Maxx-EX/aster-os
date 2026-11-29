/* P4-6 示例共享库：固定链接在库区 0x4442_5000（.text）/ 0x4442_8000（.data）。
 * demo_ptr 是指向 demo_base 的全局指针 —— 链接器会为它生成一条
 * R_AARCH64_RELATIVE 重定位，内核里的 ld-aster 逻辑负责把它打成真地址。
 */
/* static：局部符号，指针初始化会走 R_AARCH64_RELATIVE（而不是 ABS64） */
static int demo_base = 0x11223344;
int *demo_ptr = &demo_base;

int demo_add(int a, int b) {
    /* 故意先读一次 demo_ptr：重定位没打对就会读到野地址，测试能立刻看出来 */
    if (demo_ptr != &demo_base) {
        return -1;
    }
    return a + b;
}

int demo_magic(void) { return *demo_ptr; }

/* 外部符号：定义在 libm.so 里，本库只声明 —— 链接时产生一条 JUMP_SLOT，
 * 装库时由内核从另一个库槽的导出表解析（跨库重定位）。
 */
extern int mul2(int x);
int demo_sq(int x) { return mul2(x); }

/* P4-6 跨库测试用共享库：只导出 mul2 / mul2_data，装进库槽 0。
 * libdemo.so 引用 mul2 → 链接时生成一条 R_AARCH64_JUMP_SLOT，
 * 内核在装 libdemo 时必须从"另一个库"的导出表里解析出 mul2 的地址。
 */
int mul2_data = 0x556677;

int mul2(int x) { return x * 2; }

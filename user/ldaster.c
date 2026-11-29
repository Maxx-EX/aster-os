/* ld-aster.so —— 库区里的动态链接器自检模块（P4-6）
 * 它自己也是按库区固定地址（代码 0x4442_5000 / 数据 0x4442_8000）链的共享库，
 * 被内核 load_so 装进来时同样会吃到一条 R_AARCH64_RELATIVE（ld_ptr）。
 * 导出 ld_selfcheck()：把重定位结果读回来做自检，返回 0x1D07 表示"链接器在这一层活了"。
 */
static int ld_tag = 0x1D07;
int *ld_ptr = &ld_tag;

int ld_selfcheck(void) {
    if (ld_ptr != &ld_tag) {
        return -1; /* 重定位没打对 */
    }
    return *ld_ptr;
}

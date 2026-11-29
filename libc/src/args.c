/* 内核 exec 时把参数串放在栈顶下方，x0=指针、x1=长度；start.S 存到这两个全局 */
char *__ast_args;
long __ast_args_len;

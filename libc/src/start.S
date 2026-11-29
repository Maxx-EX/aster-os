/* AsterLibc — 程序入口
 * 内核：ELR=CODE(_start)，SP_EL0=栈顶；x0=参数串指针，x1=长度（无参时 0）
 * 约定 main() 的返回值就是 exit 的退出码。
 */
.section .text.start
.global _start
_start:
    adrp x9, __ast_args
    add  x9, x9, :lo12:__ast_args
    str  x0, [x9]
    adrp x9, __ast_args_len
    add  x9, x9, :lo12:__ast_args_len
    str  x1, [x9]
    bl main
    mov x8, #93        /* exit */
    svc #0
1:  b 1b

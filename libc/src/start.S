/* AsterLibc — 程序入口：内核把 ELR 指向 CODE（_start），SP_EL0 给栈顶
 * 约定 main() 的返回值就是 exit 的退出码。
 */
.section .text.start
.global _start
_start:
    bl main
    mov x8, #93        /* exit */
    svc #0
1:  b 1b

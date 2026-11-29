/* dlmain 的入口（P4-6）：不带参数，main 返回即 exit
 * 不用 AsterLibc 的 start.S —— 那份引用 __ast_args，-pie 链接会要求 PIC 绑定。
 */
.section .text.start
.global _start
_start:
    bl main
    mov x8, #93
    svc #0
1:  b 1b

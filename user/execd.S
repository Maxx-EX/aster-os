.section .text
.global _start
_start:
    mov x0, #1
    adr x1, before
    mov x2, #12
    mov x8, #64
    svc #0

    /* execve("hello")：原地把本进程换成 hello */
    adr x0, pname
    mov x1, #0          /* 不传参数：老测试只设了 x0 */
    mov x8, #221
    svc #0

    /* 成功不会回来；回来就是失败 */
    mov x0, #1
    adr x1, fail
    mov x2, #10
    mov x8, #64
    svc #0
    mov x8, #93
    mov x0, #1
    svc #0

.section .rodata
before: .ascii "EXEC-BEFORE\n"
fail:   .ascii "EXEC-FAIL\n"
pname:  .asciz "hello"

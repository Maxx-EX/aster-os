.section .text
.global _start
_start:
    sub sp, sp, #32
    mov x8, #220
    svc #0
    cbnz x0, .Lparent

    /* 子进程：睡 5ms 再 exit(7)，确保父先进入 wait 阻塞 */
    mov x0, #5
    mov x8, #1000
    svc #0
    mov x0, #7
    mov x8, #93
    svc #0

.Lparent:
    /* wait(-1)：等任意子进程僵尸，拿到退出码 */
    mov x0, #-1
    mov x8, #260
    svc #0
    cmp x0, #7
    b.eq .Lok
    adr x1, bad
    mov x2, #9
    b .Lout
.Lok:
    adr x1, ok
    mov x2, #9
.Lout:
    mov x0, #1
    mov x8, #64
    svc #0
    mov x8, #93
    mov x0, #0
    svc #0

.section .rodata
ok:  .ascii "WAIT-7-OK\n"
bad: .ascii "WAIT-X-BAD\n"

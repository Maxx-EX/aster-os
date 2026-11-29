/* Aster 栈缺页测试 —— 栈 VMA 向下增长（P4-2）
 *
 * 每个任务只映射了栈顶 1 页（0x444EF000..0x444F0000）。这里把 SP 一路
 * 往下挪 4 页（到 0x444EB000），每层写一个值再读回：每次第一次访问都会
 * 先吃 Data Abort，内核 fault() 补页后重新执行 —— 栈就这么"长"下去。
 */
    .section .text.start, "ax"
    .global _start

_start:
    mov     x9, sp                   /* 0x444F0000 */
    mov     x10, #0x1000
    mov     x11, #0x51
    mov     x13, #0
.Lloop:
    sub     x9, x9, x10              /* 往下挪一页 */
    str     x11, [x9]                /* ← 缺页 */
    ldr     x12, [x9]
    cmp     x12, x11
    b.ne    .Lbad
    add     x11, x11, #1
    add     x13, x13, #1
    cmp     x13, #4
    b.lo    .Lloop

    /* 恢复 SP 到栈顶，打印结果 */
    mov     sp, x9
    add     sp, sp, #0x4000
    mov     x0, #1
    adr     x1, msg_ok
    mov     x2, #(msg_ok_end - msg_ok)
    mov     x8, #64
    svc     #0
    mov     x0, #0
    mov     x8, #93
    svc     #0

.Lbad:
    mov     x0, #1
    adr     x1, msg_bad
    mov     x2, #(msg_bad_end - msg_bad)
    mov     x8, #64
    svc     #0
    mov     x0, #1
    mov     x8, #93
    svc     #0
1:  b       1b

    .section .rodata, "a"
msg_ok:
    .ascii  "STACK-PAGE: OK\n"
msg_ok_end:
msg_bad:
    .ascii  "STACK-PAGE: FAIL\n"
msg_bad_end:

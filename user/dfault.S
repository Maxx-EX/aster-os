/* Aster 缺页测试 —— 数据 VMA 按需增长（P4-2）
 *
 * 内核给每个任务只映射了数据区第一页（0x44405000）。这里故意去写
 * 第二页（0x44406000）和第六页（0x4440A000）：两条 str 都会先触发
 * Data Abort (EC=0x24)，内核的 fault() 现场补一页零页、刷 TLB，
 * 然后重新执行同一条指令 —— 程序自己感觉不到，写进去再读回来必须相等。
 *
 * 打印 "DATA-PAGE: OK" 表示两次缺页都被正确补齐。
 */
    .section .text.start, "ax"
    .global _start

_start:
    movz    x20, #0x4440, lsl #16
    add     x20, x20, #0x6000        /* 0x44406000 = 数据区第 2 页 */
    mov     x21, #0x1111
    str     x21, [x20]               /* ← 缺页 #1 */
    ldr     x22, [x20]
    cmp     x21, x22
    b.ne    .Lbad

    add     x23, x20, #0x4000        /* 0x4440A000 = 数据区第 6 页 */
    mov     x24, #0x2222
    str     x24, [x23]               /* ← 缺页 #2 */
    ldr     x25, [x23]
    cmp     x24, x25
    b.ne    .Lbad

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
    .ascii  "DATA-PAGE: OK\n"
msg_ok_end:
msg_bad:
    .ascii  "DATA-PAGE: FAIL\n"
msg_bad_end:

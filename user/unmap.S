/* Aster 系统调用指针校验测试（P4-2 补丁）
 *
 * 数据 VMA 是"承诺"：0x44407000 在范围内但还没被缺页补上（没映射）。
 * 把这个地址直接交给 write(1, ptr, 16)：
 *   - 修好之后：内核查"已映射"直接返回 -EFAULT，程序打印 UNMAPPED: EFAULT；
 *   - 修之前：内核拿这个指针去 from_raw_parts，自己吃一个内核态
 *     Data Abort（EC=0x21），整机 panic。
 */
    .section .text.start, "ax"
    .global _start

_start:
    movz    x3, #0x4440, lsl #16
    add     x3, x3, #0x7000          /* 0x44407000：VMA 内、未映射 */
    mov     x0, #1
    mov     x1, x3
    mov     x2, #16
    mov     x8, #64                  /* write */
    svc     #0
    cmn     x0, #14                  /* x0 == -14 (EFAULT) ? */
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
    .ascii  "UNMAPPED: EFAULT\n"
msg_ok_end:
msg_bad:
    .ascii  "UNMAPPED: BAD\n"
msg_bad_end:

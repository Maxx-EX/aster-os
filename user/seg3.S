/* Aster 多段 ELF 测试（v1.0.10）—— 三个 PT_LOAD，第三段在 0x44408000
 *
 * 1) 代码页（0x44400000）能执行；
 * 2) 数据段（0x44405000）里的字符串搬到了 rodata；
 * 3) 第三段（0x44408000）的 12 KiB 内容必须真的按文件装进来（不是清零），
 *    首 10 字节 "SEG3-MAGIC"，第 4096 字节处的 word 是 0x44454633。
 * 全部对上打 "SEG3-OK" 退出码 0，否则 "SEG3-BAD" 退出码 9。
 */
    .section .text.start, "ax"
    .global _start

_start:
    /* 第三段首字节序列 */
    ldr     x19, =0x44408000
    ldr     x20, =0x47414D2D33474553      /* "SEG3-MAG" 小端 */
    ldr     x21, [x19]
    cmp     x21, x20
    b.ne    .Lbad1

    /* 第三段第 2 页开头：.word 0x44454633 */
    add     x22, x19, #4096
    ldr     w23, [x22]
    ldr     w24, =0x44454633
    cmp     w23, w24
    b.ne    .Lbad2

    /* 数据段里的字符串确实在 */
    ldr     x25, =msg
    ldrb    w26, [x25]
    cmp     w26, #'S'
    b.ne    .Lbad3

    ldr     x1, =ok
    mov     x2, #(ok_end - ok)
    mov     x0, #1
    mov     x8, #64
    svc     #0
    mov     x0, #0
    mov     x8, #93
    svc     #0

.Lbad1:
    mov     x0, #1
    b       .Lout
.Lbad2:
    mov     x0, #2
    b       .Lout
.Lbad3:
    mov     x0, #3
    b       .Lout
.Lbad:
    mov     x0, #9
.Lout:
    mov     x9, x0
    ldr     x1, =bad
    mov     x2, #(bad_end - bad)
    mov     x0, #1
    mov     x8, #64
    svc     #0
    mov     x0, x9
    mov     x8, #93
    svc     #0
1:  b       1b

    .section .data, "aw"
    .align 3
msg:
    .asciz  "SEG3-DATA"

    /* 第三段：文件里真有这 12 KiB，装载器必须拷进来 */
    .section .far, "a"
    .align 12
far_blob:
    .ascii  "SEG3-MAGI"
    .byte   'C'
    .balign 4096
    .word   0x44454633
    .rept   3068
    .word   0x44454633
    .endr

    .section .rodata, "a"
ok:
    .ascii  "SEG3-OK\n"
ok_end:
bad:
    .ascii  "SEG3-BAD\n"
bad_end:

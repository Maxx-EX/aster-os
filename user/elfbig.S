/* Aster 多页数据段测试（P4-2）—— 数据段 .bss 跨 3 页
 *
 * 内核 ELF 加载器按 PT_LOAD 的 p_memsz 分配并清零 3 页数据，
 * 程序检查三段（0x44402000 / 0x44403000 / 0x44404000）初始都是 0，
 * 分别写入不同值再读回 —— 跨页读写必须都成立，否则打印 BAD。
 */
    .section .text.start, "ax"
    .global _start

_start:
    ldr     x19, =g_big
    /* 三页初始必须全 0 */
    mov     x20, #0
.Lchk:
    lsl     x21, x20, #12
    add     x22, x19, x21
    ldr     x23, [x22]
    cbnz    x23, .Lbad

    /* 每页写入不同值 */
.Lfill:
    mov     x20, #0
.Lw:
    lsl     x21, x20, #12
    add     x22, x19, x21
    add     x23, x20, #0x51
    str     x23, [x22]
    add     x20, x20, #1
    cmp     x20, #3
    b.lo    .Lw

    /* 再逐页读回比对 */
    mov     x20, #0
.Lr:
    lsl     x21, x20, #12
    add     x22, x19, x21
    ldr     x23, [x22]
    add     x24, x20, #0x51
    cmp     x23, x24
    b.ne    .Lbad
    add     x20, x20, #1
    cmp     x20, #3
    b.lo    .Lr

    ldr     x1, =msg_ok
    mov     x2, #(msg_ok_end - msg_ok)
    mov     x0, #1
    mov     x8, #64
    svc     #0
    mov     x0, #0
    mov     x8, #93
    svc     #0

.Lbad:
    ldr     x1, =msg_bad
    mov     x2, #(msg_bad_end - msg_bad)
    mov     x0, #1
    mov     x8, #64
    svc     #0
    mov     x0, #9
    mov     x8, #93
    svc     #0
1:  b       1b

    .section .bss, "aw", @nobits
    .align 12
g_big:
    .space  12288

    .section .rodata, "a"
msg_ok:
    .ascii  "BIG-BSS: OK\n"
msg_ok_end:
msg_bad:
    .ascii  "BIG-BSS: BAD\n"
msg_bad_end:

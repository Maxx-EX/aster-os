/* Aster 用户态 ELF 示例 —— 故意做成"代码页 + 数据页"两段
 *
 * 存在的意义：`.text` 落在 0x4440_0000（EL0 只读可执行），`.data/.rodata/.bss`
 * 落在 0x4440_5000（EL0 可写不可执行）—— 内核的 ELF 加载器必须按 PT_LOAD
 * 的 p_flags 分别装进两个页，这正是 W^X 在 ELF 上的样子。
 *
 * 顺带自检 .bss 是否被清零（没清零就打印 BSS BAD 并退出码 9）。
 */
    .section .text.start, "ax"
    .global _start

_start:
    /* 取任务号，转成字符放栈上 */
    mov     x8, #172                /* getpid */
    svc     #0
    add     x0, x0, #'0'
    sub     sp, sp, #32
    strb    w0, [sp]

    /* 打印 "TASK " */
    ldr     x1, =prefix
    mov     x2, #5
    mov     x0, #1
    mov     x8, #64
    svc     #0

    /* 打印任务号（write 会把 fd 换成返回值，第二次得重新设 x0） */
    mov     x1, sp
    mov     x2, #1
    mov     x0, #1
    mov     x8, #64
    svc     #0

    /* 换行 */
    ldr     x1, =nl
    mov     x2, #1
    mov     x0, #1
    mov     x8, #64
    svc     #0

    /* .bss 必须被加载器清零 */
    ldr     x1, =g_counter
    ldr     w3, [x1]
    cbnz    w3, .Lbadbss
    mov     w3, #1
    str     w3, [x1]

    ldr     x1, =bssok
    mov     x2, #7
    mov     x0, #1
    mov     x8, #64
    svc     #0

    mov     x0, #0
    mov     x8, #93                 /* exit(0) */
    svc     #0

.Lbadbss:
    ldr     x1, =bssbad
    mov     x2, #8
    mov     x0, #1
    mov     x8, #64
    svc     #0
    mov     x0, #9
    mov     x8, #93
    svc     #0

    .section .rodata, "a"
prefix:  .ascii "TASK "
nl:      .ascii "\n"
bssok:   .ascii "BSS OK\n"
bssbad:  .ascii "BSS BAD\n"

    .section .bss, "aw", %nobits
    .align 3
g_counter:
    .space 8

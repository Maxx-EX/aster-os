/* P4-4：线程 —— clone(entry, arg, sp, tls) 共享地址空间
 *   主线程 clone 两个线程（各自栈、各自 TLS），等它们 join（wait）
 *   线程写全局变量 → 主线程看得到（共享页表 = 真线程）
 *   线程写自己栈、读自己 TLS → 证明栈与 TPIDR_EL0 是每任务状态
 */
.section .text
.global _start
_start:
    /* 主线程 TLS 必须是 0（没设过） */
    mrs x10, tpidr_el0
    cbnz x10, .Lbad

    /* 共享计数放在主线程栈页（代码页只读，写不了；同一地址空间里谁都看得到） */
    ldr x9, lit_g
    str wzr, [x9]

    /* 线程 A：入口 th_a，arg=1，栈 STACK_TOP-0x1000，TLS 0x1111 */
    adr x0, th_a
    mov x1, #1
    ldr x2, lit_spa
    mov x3, #0x1111
    mov x8, #222
    svc #0
    cmp x0, #0
    b.le .Lbad
    mov x19, x0

    /* 线程 B：入口 th_b，arg=2，栈 STACK_TOP-0x3000，TLS 0x2222 */
    adr x0, th_b
    mov x1, #2
    ldr x2, lit_spb
    mov x3, #0x2222
    mov x8, #222
    svc #0
    cmp x0, #0
    b.le .Lbad
    mov x20, x0

    /* join A、join B：退出码都应是 3 */
    mov x0, x19
    mov x8, #260
    svc #0
    cmp x0, #3
    b.ne .Lbad
    mov x0, x20
    mov x8, #260
    svc #0
    cmp x0, #3
    b.ne .Lbad

    adr x1, s_threads
    mov x2, #13
    bl p

    /* 共享内存：两个线程各对 g 加 1，主线程应看到 2 */
    ldr x9, lit_g
    ldr w10, [x9]
    cmp w10, #2
    b.ne .Lbad
    adr x1, s_shared
    mov x2, #15
    bl p

    mov x8, #93
    mov x0, #0
    svc #0

/* ---- 线程 A ---- */
th_a:
    mrs x10, tpidr_el0
    mov x11, #0x1111
    cmp x10, x11
    b.ne .Lbad_a
    /* 栈独立性：在自己栈上写 0xAAAA，读回必须还是它 */
    sub x12, sp, #16
    mov x13, #0xAAAA
    str x13, [x12]
    ldr x14, [x12]
    cmp x14, x13
    b.ne .Lbad_a
    ldr x9, lit_g
    ldr w10, [x9]
    add w10, w10, #1
    str w10, [x9]
    adr x1, s_ta
    mov x2, #9
    bl p
    mov x0, #3
    mov x8, #93
    svc #0

/* ---- 线程 B ---- */
th_b:
    mrs x10, tpidr_el0
    mov x11, #0x2222
    cmp x10, x11
    b.ne .Lbad_b
    sub x12, sp, #16
    mov x13, #0xBBBB
    str x13, [x12]
    ldr x14, [x12]
    cmp x14, x13
    b.ne .Lbad_b
    ldr x9, lit_g
    ldr w10, [x9]
    add w10, w10, #1
    str w10, [x9]
    adr x1, s_tb
    mov x2, #9
    bl p
    mov x0, #3
    mov x8, #93
    svc #0

/* write(1, x1, x2) */
p:
    mov x0, #1
    mov x8, #64
    svc #0
    ret

.Lbad_a:
    adr x1, s_bad_a
    mov x2, #10
    b .Lout_bad
.Lbad_b:
    adr x1, s_bad_b
    mov x2, #10
    b .Lout_bad
.Lbad:
    adr x1, s_bad
    mov x2, #13
.Lout_bad:
    bl p
    mov x8, #93
    mov x0, #1
    svc #0

.section .rodata
.balign 8
lit_g:   .quad 0x444EEFF0
lit_spa: .quad 0x444EE000
lit_spb: .quad 0x444EC000
s_ta:       .ascii "THREAD-A\n"
s_tb:       .ascii "THREAD-B\n"
s_threads:  .ascii "THREADS-2-OK\n"
s_shared:   .ascii "SHARED-MEM-OK\n"
s_bad:      .ascii "THREAD-X-BAD\n"
s_bad_a:    .ascii "TLS-A-BAD\n"
s_bad_b:    .ascii "TLS-B-BAD\n"



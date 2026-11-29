.section .text
.global _start
_start:
    sub sp, sp, #32
    mov w1, #1
    str w1, [sp, #8]        // fork 前共享页里的值
    mov x8, #220
    svc #0
    cbnz x0, .Lparent

    /* 子进程：先睡一会儿，让父先写（父写会触发 COW 拆页） */
    mov x0, #15
    mov x8, #1000
    svc #0
    ldr w3, [sp, #8]
    cmp w3, #1
    b.eq .Lchild_ok
    adr x1, child_bad
    mov x2, #9
    b .Lchild_out
.Lchild_ok:
    adr x1, child_ok
    mov x2, #9
.Lchild_out:
    mov x0, #1
    mov x8, #64
    svc #0
    mov x8, #93
    mov x0, #0
    svc #0

.Lparent:
    /* 父进程写自己的栈：同一物理页现在只读，必须复制一页 */
    mov w4, #9
    str w4, [sp, #8]
    ldr w3, [sp, #8]
    adr x1, parent_ok
    mov x2, #9
    cmp w3, #9
    b.eq .Lpar_out
    adr x1, parent_bad
    mov x2, #9
.Lpar_out:
    mov x0, #1
    mov x8, #64
    svc #0
    mov x8, #93
    mov x0, #0
    svc #0

.section .rodata
child_ok:   .ascii "COW-C-OK\n"
child_bad:  .ascii "COW-C-BAD\n"
parent_ok:  .ascii "COW-P-OK\n"
parent_bad: .ascii "COW-P-BAD\n"

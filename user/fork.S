.section .text
.global _start
_start:
    sub sp, sp, #32
    mov w1, #1
    str w1, [sp, #8]        // 父先写 1
    mov x8, #220            // fork
    svc #0
    cbnz x0, .Lparent
    // 子进程：改自己栈上的值为 2，再读回来
    mov w2, #2
    str w2, [sp, #8]
    ldr w3, [sp, #8]
    cmp w3, #2
    b.eq .Lchild_ok
    adr x1, child_bad
    mov x2, #10
    b .Lchild_out
.Lchild_ok:
    adr x1, child_ok
    mov x2, #9
.Lchild_out:
    mov x0, #1              // stdout
    mov x8, #64             // write
    svc #0
    mov x8, #93             // exit(0)
    mov x0, #0
    svc #0

.Lparent:
    // 父：子进程改了它自己的栈，父这里读到的必须还是 1
    ldr w3, [sp, #8]
    cmp w3, #1
    b.eq .Lpar_ok
    adr x1, parent_bad
    mov x2, #11
    b .Lpar_out
.Lpar_ok:
    adr x1, parent_ok
    mov x2, #10
.Lpar_out:
    mov x0, #1
    mov x8, #64
    svc #0
    mov x8, #93
    mov x0, #0
    svc #0

.section .rodata
child_ok:    .ascii "CHILD-OK\n"
child_bad:   .ascii "CHILD-BAD\n"
parent_ok:   .ascii "PARENT-OK\n"
parent_bad:  .ascii "PARENT-BAD\n"

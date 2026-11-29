/* Aster 阻塞/唤醒测试 —— 两个任务各自 sleep(30ms) 三轮（P4-3）
 *
 * sleep 走自定义系统调用 1000：当前任务标 Blocked、把 CPU 让给另一个；
 * 定时器 tick 到点后由 sched::wake_due 唤醒。两任务必须严格轮流打印：
 * 一个在睡眠时，另一个独占运行。
 */
    .section .text.start, "ax"
    .global _start

_start:
    mov     x8, #172                /* getpid */
    svc     #0
    mov     x19, x0
    mov     x20, #3

.Lloop:
    /* 拼整行 "S n\n" 一次写，避免两个任务在串口上把行拆开 */
    sub     x21, sp, #32
    mov     w0, #'S'
    strb    w0, [x21, #0]
    add     w0, w19, #'0'
    strb    w0, [x21, #1]
    mov     w0, #'\n'
    strb    w0, [x21, #2]
    mov     x0, #1
    mov     x1, x21
    mov     x2, #3
    mov     x8, #64
    svc     #0

    mov     x0, #30                 /* sleep 30 ms */
    mov     x8, #1000
    svc     #0

    sub     x20, x20, #1
    cbnz    x20, .Lloop

    mov     x0, #0
    mov     x8, #93
    svc     #0
1:  b       1b

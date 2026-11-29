/* AsterLibc — pthread 基础
 * 无线程局部存储段（不做 __thread），TCB 自己 malloc，指针写进 TPIDR_EL0。
 * 栈 16 KiB 从堆里拿：内核 clone 只要求"可写 VMA 内 + 16 对齐"。
 */
#include <aster/pthread.h>
#include <aster/stdlib.h>
#include <aster/sys.h>
#include <aster/stdio.h>

#define STACK_SIZE 16384UL

typedef struct {
    unsigned long self;
    long tid;
    void *(*fn)(void *);
    void *arg;
    void *stack;
} tcb_t;

static void tramp(tcb_t *t) __attribute__((noreturn));
static void tramp(tcb_t *t) {
    t->fn(t->arg);
    ast_exit(0);
}

void *pthread_self(void) {
    unsigned long v;
    __asm__ volatile("mrs %0, tpidr_el0" : "=r"(v));
    return (void *)v;
}

int pthread_create(pthread_t *t, void *(*fn)(void *), void *arg) {
    if (!t || !fn) {
        return -1;
    }
    tcb_t *c = malloc(sizeof(tcb_t));
    if (!c) {
        return -2;
    }
    void *st = malloc(STACK_SIZE);
    if (!st) {
        free(c);
        return -3;
    }
    unsigned long top = ((unsigned long)st + STACK_SIZE) & ~15UL;
    c->self = (unsigned long)c;
    c->fn = fn;
    c->arg = arg;
    c->stack = st;
    long tid = ast_clone((long)tramp, (long)c, (long)top, (long)c);
    if (tid <= 0) {
        free(st);
        free(c);
        return -4;
    }
    c->tid = tid;
    t->tid = tid;
    t->tcb = c;
    return 0;
}

int pthread_join(pthread_t t, void **ret) {
    long code = ast_wait(t.tid);
    if (code < 0) {
        return -1;
    }
    tcb_t *c = t.tcb;
    if (c) {
        free(c->stack);
        free(c);
    }
    if (ret) {
        *ret = 0;
    }
    return 0;
}

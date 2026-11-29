/* AsterLibc — pthread 基础（直接压在内核 clone 上，无 futex）
 *   pthread_create：malloc 16 KiB 栈 + malloc TCB，clone(entry, tcb, 栈顶, tcb)
 *   pthread_join：wait(tid)
 *   pthread_self：读 TPIDR_EL0（每任务由内核切换时写入）
 */
#ifndef ASTER_PTHREAD_H
#define ASTER_PTHREAD_H

typedef struct {
    long tid;
    void *tcb;
} pthread_t;

int pthread_create(pthread_t *t, void *(*fn)(void *), void *arg);
int pthread_join(pthread_t t, void **ret);
void *pthread_self(void);

#endif

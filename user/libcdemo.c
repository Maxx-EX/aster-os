/* AsterLibc 冒烟测试：printf / slab malloc / string / pthread
 * 期望输出：PRINTF-OK / HEAP-OK / STR-OK / PTHREAD-OK / LIBC-OK
 */
#include <aster/stdio.h>
#include <aster/stdlib.h>
#include <aster/string.h>
#include <aster/pthread.h>

static int failures;

static void *worker(void *arg) {
    int id = (int)(long)arg;
    printf("THREAD-%c tls=%p\n", id == 1 ? 'A' : 'B', pthread_self());
    return (void *)(long)(id * 10);
}

int main(void) {
    printf("PRINTF-OK %d %x %08x %s %c\n", -42, 0xbeef, 0x1234, "str", 'Z');

    void *a = malloc(40);
    void *b = malloc(40);
    if (!a || !b || a == b) {
        printf("MALLOC-BAD\n");
        failures++;
    } else {
        free(a);
        void *c = malloc(40);
        if (c != a) {
            printf("REUSE-BAD\n");
            failures++;
        } else {
            printf("HEAP-OK\n");
        }
        free(b);
        free(c);
    }

    char s[32];
    strcpy(s, "aster");
    if (strlen(s) == 5 && strcmp(s, "aster") == 0) {
        printf("STR-OK\n");
    } else {
        printf("STR-BAD\n");
        failures++;
    }
    memset(s, 'x', 4);
    s[4] = 0;
    if (strcmp(s, "xxxx") != 0) {
        failures++;
    }

    pthread_t t1, t2;
    if (pthread_create(&t1, worker, (void *)1) != 0 ||
        pthread_create(&t2, worker, (void *)2) != 0) {
        printf("PTHREAD-BAD\n");
        failures++;
    } else {
        pthread_join(t1, 0);
        pthread_join(t2, 0);
        printf("PTHREAD-OK\n");
    }

    if (failures) {
        printf("LIBC-BAD %d\n", failures);
    } else {
        printf("LIBC-OK\n");
    }
    return failures;
}

/* AsterLibc — slab 分配器
 * 八档固定大小（16..2048），每档一条自由链；大块走 first-fit 链。
 * 内存来自 __heap_start 的 bump 指针，超过 DATA_MAX 返回 0。
 * 块头 16 字节：{class, size}，数据区因此 16 字节对齐。
 */
#include <aster/stdlib.h>
#include <aster/string.h>

extern char __heap_start[];

#define HEAP_LIMIT USER_DATA_MAX
#define HDR 16UL
#define BIG 0xFF

static unsigned char *bump;
static void *free_head[MALLOC_CLASSES];
static void *big_head;

static const unsigned long cls_size[MALLOC_CLASSES] = {16, 32, 64, 128, 256, 512, 1024, 2048};

static void *arena(unsigned long need) {
    if (!bump) {
        bump = (unsigned char *)__heap_start;
    }
    unsigned char *p = bump;
    if ((unsigned long)p + need > HEAP_LIMIT) {
        return 0;
    }
    bump = p + need;
    return p;
}

void *malloc(unsigned long size) {
    if (size == 0) {
        return 0;
    }
    unsigned long total = size + HDR;
    if (total <= 2048) {
        unsigned c = 0;
        while (c < MALLOC_CLASSES && cls_size[c] < total) {
            c++;
        }
        if (c == MALLOC_CLASSES) {
            c = MALLOC_CLASSES - 1;
        }
        void *p = free_head[c];
        if (p) {
            free_head[c] = *(void **)p;
        } else {
            p = arena(cls_size[c]);
            if (!p) {
                return 0;
            }
        }
        *(unsigned long *)p = c;
        *(unsigned long *)((unsigned char *)p + 8) = cls_size[c];
        return (unsigned char *)p + HDR;
    }

    /* 大块：先扫自由链找够大的（first fit，不切分） */
    void **pp = &big_head;
    while (*pp) {
        unsigned long sz = *(unsigned long *)((unsigned char *)*pp + 8);
        if (sz >= total) {
            void *p = *pp;
            *pp = *(void **)p;
            *(unsigned long *)p = BIG;
            return (unsigned char *)p + HDR;
        }
        pp = (void **)*pp;
    }
    void *p = arena(total);
    if (!p) {
        return 0;
    }
    *(unsigned long *)p = BIG;
    *(unsigned long *)((unsigned char *)p + 8) = total;
    return (unsigned char *)p + HDR;
}

void free(void *p) {
    if (!p) {
        return;
    }
    unsigned char *b = (unsigned char *)p - HDR;
    unsigned long cls = *(unsigned long *)b;
    if (cls < MALLOC_CLASSES) {
        *(void **)b = free_head[cls];
        free_head[cls] = b;
    } else {
        *(void **)b = big_head;
        big_head = b;
    }
}

void *calloc(unsigned long n, unsigned long size) {
    unsigned long total = n * size;
    void *p = malloc(total);
    if (p) {
        memset(p, 0, total);
    }
    return p;
}

void *realloc(void *p, unsigned long size) {
    if (!p) {
        return malloc(size);
    }
    unsigned char *b = (unsigned char *)p - HDR;
    unsigned long old = *(unsigned long *)(b + 8) - HDR;
    if (size <= old) {
        return p;
    }
    void *q = malloc(size);
    if (!q) {
        return 0;
    }
    memcpy(q, p, old);
    free(p);
    return q;
}

int atoi(const char *s) {
    int sign = 1, v = 0;
    while (*s == ' ' || *s == '\t') {
        s++;
    }
    if (*s == '-') {
        sign = -1;
        s++;
    } else if (*s == '+') {
        s++;
    }
    while (*s >= '0' && *s <= '9') {
        v = v * 10 + (*s - '0');
        s++;
    }
    return sign * v;
}

void exit(int code) {
    ast_exit(code);
}

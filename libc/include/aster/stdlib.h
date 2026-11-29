/* AsterLibc — slab 分配器（16/32/…/2048 八档 + 大块 first-fit）
 * 堆是链接脚本给出的 __heap_start，上界 DATA_MAX（内核 data VMA 会自动补页）。
 */
#ifndef ASTER_STDLIB_H
#define ASTER_STDLIB_H

#include <aster/sys.h>

#define MALLOC_CLASSES 8

void *malloc(unsigned long size);
void free(void *p);
void *calloc(unsigned long n, unsigned long size);
void *realloc(void *p, unsigned long size);

int atoi(const char *s);

__attribute__((noreturn)) void exit(int code);

#endif

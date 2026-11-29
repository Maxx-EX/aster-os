/* AsterLibc — string.h（无 SIMD，全部标量实现，代码小） */
#ifndef ASTER_STRING_H
#define ASTER_STRING_H

#include <aster/sys.h>

void *memcpy(void *dst, const void *src, unsigned long n);
void *memset(void *dst, int c, unsigned long n);
void *memmove(void *dst, const void *src, unsigned long n);
int memcmp(const void *a, const void *b, unsigned long n);
unsigned long strlen(const char *s);
int strcmp(const char *a, const char *b);
int strncmp(const char *a, const char *b, unsigned long n);
char *strcpy(char *dst, const char *src);
char *strncpy(char *dst, const char *src, unsigned long n);
char *strchr(const char *s, int c);

#endif

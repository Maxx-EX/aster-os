/* AsterLibc — 极简 stdio：printf / puts / putchar / vprintf
 * 只做整数与字符串；浮点留给 P4-6 之后（当前内核 -mgeneral-regs-only）。
 */
#ifndef ASTER_STDIO_H
#define ASTER_STDIO_H

#include <aster/sys.h>

int printf(const char *fmt, ...);
int puts(const char *s);
int putchar(int c);

#endif

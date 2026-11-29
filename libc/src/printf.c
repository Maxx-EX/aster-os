/* AsterLibc — printf：%d %u %x %p %s %c %%，支持 0 填充与最小宽度
 * 不依赖 stdio 之外的东西；内部拼一个 512 字节行缓冲再一次 write。
 */
#include <aster/stdio.h>
#include <aster/string.h>
#include <aster/stdlib.h>

#define LINE 512

static char buf[LINE];
static unsigned long blen;
static int truncated;

static void flush(void) {
    if (blen) {
        ast_write(1, buf, blen);
        blen = 0;
    }
}

static void emit(char c) {
    if (blen == LINE) {
        flush();
    }
    buf[blen++] = c;
}

static void pad(char c, int n) {
    while (n-- > 0) {
        emit(c);
    }
}

static void num(unsigned long v, int base, int width, char padc, int neg) {
    char tmp[24];
    int n = 0;
    if (v == 0) {
        tmp[n++] = '0';
    }
    while (v) {
        unsigned long d = v % (unsigned long)base;
        tmp[n++] = (char)(d < 10 ? '0' + d : 'a' + d - 10);
        v /= (unsigned long)base;
    }
    if (neg) {
        emit('-');
    }
    pad(padc, width - n);
    while (n) {
        emit(tmp[--n]);
    }
}

int printf(const char *fmt, ...) {
    __builtin_va_list ap;
    __builtin_va_start(ap, fmt);
    truncated = 0;
    for (const char *p = fmt; *p; p++) {
        if (*p != '%') {
            emit(*p);
            continue;
        }
        p++;
        char padc = ' ';
        int width = 0;
        int left = 0;
        if (*p == '-') {
            left = 1;
            p++;
        }
        if (*p == '0') {
            padc = '0';
            p++;
        }
        while (*p >= '0' && *p <= '9') {
            width = width * 10 + (*p - '0');
            p++;
    }
        /* 跳过 l/ll 修饰（本平台 long 与 long long 都是 64 位） */
        while (*p == 'l') {
            p++;
        }
        switch (*p) {
        case 'd': {
            /* %d 对应 int：AArch64 变参里 int 只写 w 寄存器，按 long 读会拿到
             * 零扩展后的 0xFFFFFFD6（demo 实测 4294967254），必须按 int 取。 */
            int v = __builtin_va_arg(ap, int);
            if (v < 0) {
                num((unsigned long)(-(long)v), 10, width - 1, padc, 1);
            } else {
                num((unsigned long)v, 10, width, padc, 0);
            }
            break;
        }
        case 'u':
            num((unsigned long)__builtin_va_arg(ap, unsigned long), 10, width, padc, 0);
            break;
        case 'x':
            num((unsigned long)__builtin_va_arg(ap, unsigned long), 16, width, padc, 0);
            break;
        case 'p':
            emit('0');
            emit('x');
            num((unsigned long)__builtin_va_arg(ap, void *), 16, 0, padc, 0);
            break;
        case 's': {
            const char *s = __builtin_va_arg(ap, const char *);
            int n = (int)strlen(s);
            if (!left) {
                pad(' ', width - n);
            }
            while (*s) {
                emit(*s++);
            }
            if (left) {
                pad(' ', width - n);
            }
            break;
        }
        case 'c':
            emit((char)__builtin_va_arg(ap, int));
            break;
        case '%':
            emit('%');
            break;
        default:
            emit('%');
            emit(*p);
            break;
        }
    }
    __builtin_va_end(ap);
    flush();
    return 0;
}

int puts(const char *s) {
    unsigned long n = strlen(s);
    ast_write(1, s, n);
    ast_write(1, "\n", 1);
    return 0;
}

int putchar(int c) {
    char ch = (char)c;
    ast_write(1, &ch, 1);
    return c;
}

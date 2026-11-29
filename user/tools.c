/* Aster 用户态工具（P4-9）：ls / cat / echo
 * 用 AsterLibc 编，一个源文件靠 -DTOOL_LS / TOOL_CAT / TOOL_ECHO 分成三个程序。
 * 参数由内核 exec 时放在栈顶，start.S 存进 __ast_args。
 */
#include <aster/stdio.h>
#include <aster/stdlib.h>
#include <aster/string.h>
#include <aster/sys.h>

extern char *__ast_args;
extern long __ast_args_len;

static const char *args_skip_ws(void) {
    const char *p = __ast_args;
    if (!p) {
        return "";
    }
    while (*p == ' ' || *p == '\t') {
        p++;
    }
    return p;
}

#if defined(TOOL_LS)
/* 根目录列表：每项 32 字节（ino u32 / typ u16 / namelen u16 / name[24]） */
int main(void) {
    int fd = (int)ast_sys4(SYS_OPEN, 0, (long)"/", 0, 0);
    if (fd < 0) {
        printf("ls: 打不开根目录（没有磁盘？）\n");
        return 1;
    }
    unsigned char buf[256];
    long n;
    int count = 0;
    while ((n = ast_readdir(fd, buf, sizeof buf)) > 0) {
        for (long off = 0; off + 32 <= n; off += 32) {
            const char *nm = (const char *)(buf + off + 8);
            unsigned short nl = *(const unsigned short *)(buf + off + 6);
            char name[25];
            if (nl > 24) {
                nl = 24;
            }
            for (unsigned short i = 0; i < nl; i++) {
                name[i] = nm[i];
            }
            name[nl] = 0;
            printf("%-24s\n", name);
            count++;
        }
    }
    ast_close(fd);
    printf("共 %d 项\n", count);
    ast_exit(0);
}

#elif defined(TOOL_CAT)
int main(void) {
    const char *path = args_skip_ws();
    if (!*path) {
        printf("用法: cat <文件>\n");
        return 1;
    }
    int fd = (int)ast_sys4(SYS_OPEN, 0, (long)path, 0, 0);
    if (fd < 0) {
        printf("cat: 打不开 %s\n", path);
        return 1;
    }
    char buf[512];
    long n;
    while ((n = ast_read(fd, buf, sizeof buf)) > 0) {
        ast_write(1, buf, (unsigned long)n);
    }
    ast_close(fd);
    ast_exit(0);
}

#elif defined(TOOL_ECHO)
int main(void) {
    const char *p = args_skip_ws();
    printf("%s\n", p);
    ast_exit(0);
}

#else
#error "定义 TOOL_LS / TOOL_CAT / TOOL_ECHO 之一"
#endif

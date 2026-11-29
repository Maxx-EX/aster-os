/* ash —— Aster 用户态 shell（P4-9）
 *
 * 内核把键盘交给"前台任务"（tty.rs），这里 read(fd=0) 就能拿到字符。
 * 读不到就 sleep 20ms 再试（轮询式，真阻塞留到输入事件总线那一刀）。
 * 外部命令一律 fork + execve，父 wait 拿退出码。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

static char line[128];
static int len;

static int eq(const char *a, const char *b) {
    while (*a && *b) {
        if (*a != *b) return 0;
        a++;
        b++;
    }
    return *a == *b;
}

static void prompt(void) { printf("ash$ "); }

static void run(const char *cmd, const char *args) {
    long pid = ast_sys0(SYS_FORK);
    if (pid == 0) {
        long r = ast_sys2(SYS_EXECVE, (long)cmd, (long)args);
        printf("ash: %s: %ld\n", cmd, r);
        ast_sys1(SYS_EXIT, 127);
        for (;;) {
        }
    }
    if (pid < 0) {
        printf("ash: fork 失败 %ld\n", pid);
        return;
    }
    long code = ast_sys1(SYS_WAIT, pid);
    if (code != 0) printf("ash: %s → 退出码 %ld\n", cmd, code);
}

int main(void) {
    printf("Aster ash · 用户态 shell\n");
    printf("内置: exit · 外部: ls cat echo lt klt dyn4 ...\n");
    prompt();
    for (;;) {
        unsigned char c = 0;
        long r = ast_sys3(63, 0, (long)&c, 1);
        if (r <= 0) {
            ast_sys1(SYS_SLEEP, 40);
            continue;
        }
        if (c == '\r' || c == '\n') {
            printf("\n");
            line[len] = 0;
            if (len > 0) {
                char *p = line;
                while (*p == ' ') p++;
                char *sp = 0;
                for (char *q = p; *q; q++) {
                    if (*q == ' ') {
                        *q = 0;
                        sp = q + 1;
                        break;
                    }
                }
                if (sp) {
                    while (*sp == ' ') sp++;
                }
                if (p[0]) {
                    if (eq(p, "exit") || eq(p, "quit")) {
                        printf("ash: 再见\n");
                        return 0;
                    }
                    if (eq(p, "help")) {
                        printf("ls / cat <f> / echo <s> / lt / klt / dyn4 / exit\n");
                    } else {
                        run(p, sp ? sp : "");
                    }
                }
            }
            len = 0;
            prompt();
            continue;
        }
        if (c == 0x7F || c == 0x08) {
            if (len > 0) {
                len--;
                printf("\b \b");
            }
            continue;
        }
        if (c >= 0x20 && len < (int)sizeof(line) - 1) {
            line[len++] = (char)c;
            printf("%c", c);
        }
    }
}

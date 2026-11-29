/* P4-7 验收：kill(129) 致命信号
 * 父 fork 出子，子 sleep 5 秒；父 0.3 秒后 kill(子,9)；
 * 父 wait 拿到的退出码必须是 128+9=137。
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    long pid = ast_sys0(220); /* fork */
    if (pid == 0) {
        ast_sys1(1000, 5000); /* 子：睡 5 秒 */
        printf("CHILD-SURVIVED\n");
        return 0;
    }
    ast_sys1(1000, 300);
    long r = ast_sys2(129, pid, 9);
    printf("KILL kill(pid=%ld, sig=9) → %ld\n", pid, r);
    long code = ast_sys1(260, pid);
    printf("KILL wait → %ld\n", code);
    if (code == 137) {
        printf("KILL-OK 137\n");
        return 0;
    }
    printf("KILL-BAD %ld\n", code);
    return 1;
}

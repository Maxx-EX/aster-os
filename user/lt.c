/* P4-8 验收：clock_gettime(113) 与 getrandom(278)
 * 期望：LT <unix 秒>.<纳秒>   RND <16 字节 hex>（每次不同）
 */
#include <aster/stdio.h>
#include <aster/sys.h>

int main(void) {
    long ts[2] = {0, 0};
    long r = ast_sys2(113, 0, (long)ts);
    if (r < 0) {
        printf("LT-BAD clock=%ld\n", r);
        return 1;
    }
    printf("LT %ld.%09ld\n", ts[0], ts[1]);

    unsigned char buf[16];
    long n = ast_sys3(278, (long)buf, 16, 0);
    if (n <= 0) {
        printf("RND-BAD n=%ld\n", n);
        return 1;
    }
    printf("RND ");
    for (int i = 0; i < 16; i++) printf("%02x", buf[i]);
    printf("\n");
    printf("TIME-RND-OK\n");
    return 0;
}

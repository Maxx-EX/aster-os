/* Aster Kernel — C 侧支持代码
 * 这里放"内存安全收益不高、但需要精确控制"的东西：
 *   - 密码学常量的搬运与哈希（与引导器同一份 SHA-256 实现）
 *   - 供 Rust 调用的 C 入口
 */
#include <stdint.h>
#include <stddef.h>
#include "sha256.h"

int  aster_memeq_ct(const uint8_t *a, const uint8_t *b, size_t n);
void hmac_sha256(const uint8_t *key, size_t key_len,
                 const void *data, size_t len, uint8_t out[32]);

/* 内核侧复算镜像摘要：对 [base, base+len) 做 SHA-256 写进 out */
void aster_c_hash_image(uint64_t base, uint64_t len, uint8_t out[32])
{
    sha256((const void *)base, (size_t)len, out);
}

/* DL 锁 / 测试激活要用的通用哈希入口：任意长度输入、单次调用 */
void aster_c_sha256(const void *data, uint64_t len, uint8_t out[32])
{
    sha256(data, (size_t)len, out);
}

/* 流式 SHA-256：shell 的 csum 逐块喂数据，不需要把整份文件读进内存 */
static sha256_ctx g_csum;
void aster_c_sha_begin(void) { sha256_init(&g_csum); }
void aster_c_sha_feed(const void *d, uint64_t n) { sha256_update(&g_csum, d, (size_t)n); }
void aster_c_sha_end(uint8_t out[32]) { sha256_final(&g_csum, out); }

void aster_c_hmac(const uint8_t *key, uint64_t key_len,
                  const void *data, uint64_t len, uint8_t out[32])
{
    hmac_sha256(key, (size_t)key_len, data, (size_t)len, out);
}

/* 常量时间比较的 C 版本，给 Rust 的 chain 校验用 */
int aster_c_ct_eq(const uint8_t *a, const uint8_t *b, uint64_t n)
{
    return aster_memeq_ct(a, b, (size_t)n);
}

/* 编译期字符串，用来证明双语言链接确实通了 */
const char *aster_c_tag(void)
{
    return "C-side OK";
}

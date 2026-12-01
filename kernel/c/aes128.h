#ifndef ASTER_AES128_H
#define ASTER_AES128_H
#include <stdint.h>
#include <stddef.h>

/* AES-128-CBC 解密（TLS 客户端只需要这个方向）。
 * in/out 允许同一块缓冲；len 必须是 16 的倍数。
 * 返回去 PKCS#7 填充后的明文长度，失败返回 -1。 */
int aster_aes128_cbc_decrypt(uint8_t *out, const uint8_t *in, size_t len,
                             const uint8_t key[16], const uint8_t iv[16]);

/* AES-128-CBC 加密（len 必须是 16 的倍数，不做填充）。返回 0 成功。 */
int aster_aes128_cbc_encrypt(uint8_t *out, const uint8_t *in, size_t len,
                             const uint8_t key[16], const uint8_t iv[16]);

#endif

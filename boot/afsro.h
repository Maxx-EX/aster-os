/* Aster Boot — AsterFS 只读解析（与内核同一磁盘布局） */
#ifndef ASTER_AFSRO_H
#define ASTER_AFSRO_H

#include <stdint.h>

#define AFSRO_NDIRECT 10

typedef struct {
    uint32_t ino;
    uint16_t typ;
    uint16_t mode;
    uint32_t size;
    uint32_t parent;
    uint32_t blocks[AFSRO_NDIRECT];
} afsro_inode;

int  afsro_init(void);          /* 认盘 + 超级块校验，成功返回 1 */
int  afsro_ready(void);
uint32_t afsro_blocks(void);
int  afsro_stat(const char *name, uint32_t *size, uint32_t *ino, uint16_t *typ);
int  afsro_read_file(const char *name, void *dst, uint32_t max, uint32_t *out_len);
int  afsro_list(void);

#endif

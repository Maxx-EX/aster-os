/* Aster Boot — virtio-blk 只读驱动（modern 队列，DeviceID 2） */
#ifndef ASTER_BLK_H
#define ASTER_BLK_H

#include <stdint.h>

int      blk_init(void);        /* 找到设备并建好队列，成功返回 1 */
int      blk_ok(void);
uint64_t blk_sectors(void);
uint32_t blk_requests(void);
int      blk_read(uint64_t lba, void *buf, uint32_t bytes);  /* bytes <= 4096 */

#endif

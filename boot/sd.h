/* Aster Boot — SDHCI（EMMC）只读块设备 */
#ifndef ASTER_BOOT_SD_H
#define ASTER_BOOT_SD_H

#include <stdint.h>

/* 探测并初始化卡；成功返回 1。没有控制器（QEMU virt）直接返回 0。 */
int      sd_init(void);
int      sd_ok(void);
uint64_t sd_sectors(void);
/* 读一个 512 字节扇区；buf 至少 512 字节。 */
int      sd_read(uint64_t lba, void *buf);

#endif

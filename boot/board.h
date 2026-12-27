/* Aster — 板级差异集中在这里，换板子只改这个文件 + 编译宏 */
#ifndef ASTER_BOARD_H
#define ASTER_BOARD_H

#if defined(ASTER_BOARD_RPI3)
   /* 树莓派 3B（BCM2837，外设窗口在 0x3F000000）——QEMU 有 raspi3b 机型，可先在这里跑通 */
#  define ASTER_UART_BASE   0x3F201000UL
#  define ASTER_EMMC_BASE   0x3F300000UL   /* BCM2837 的 SDHCI（EMMC） */
#  define ASTER_RAM_BASE    0x00000000UL
#  define ASTER_LOAD_ADDR   0x00080000UL
#  define ASTER_KERNEL_ADDR 0x00800000UL
#  define ASTER_BOARD_NAME  "Raspberry Pi 3B (BCM2837)"
#elif defined(ASTER_BOARD_RPI4)
   /* 树莓派 4/5（Pi 5 的 PL011 也在同一个地址段），运行在 EL2 时要先降到 EL1 */
#  define ASTER_UART_BASE   0xFE201000UL
#  define ASTER_EMMC_BASE   0xFE340000UL   /* BCM2711 的 EMMC2 */
#  define ASTER_RAM_BASE    0x00000000UL
#  define ASTER_LOAD_ADDR   0x00080000UL
#  define ASTER_KERNEL_ADDR 0x00800000UL
#  define ASTER_BOARD_NAME  "Raspberry Pi 4/5"
#else
   /* QEMU virt（默认） */
#  define ASTER_UART_BASE   0x09000000UL
/* QEMU virt 没有 EMMC；这里给 0 表示"没有 SD 控制器" */
#  define ASTER_EMMC_BASE   0UL
#  define ASTER_RAM_BASE    0x40000000UL
#  define ASTER_LOAD_ADDR   0x40080000UL
#  define ASTER_KERNEL_ADDR 0x40400000UL
#  define ASTER_BOARD_NAME  "QEMU virt (ARM64)"
#endif

#define ASTER_KERNEL_MAX   (8UL * 1024 * 1024)      /* 内核镜像上限 8 MiB */
#define ASTER_FLASH_BUF    0x44100000UL             /* 刷写暂存区（RAM） */
#define ASTER_FLASH_MAX    (8UL * 1024 * 1024)

#endif

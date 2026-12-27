/* Aster Boot — virtio-blk（DeviceID 2）只读驱动
 *
 * 与内核里那份完全独立：引导器不能假设内核已经初始化过任何东西，
 * 也不该为了一个读盘功能去链接内核代码。布局照抄 QEMU virt 的
 * virtio-mmio（0x0a000000 起 32 个槽，每槽 0x200 字节）。
 *
 * 只支持 modern（version 2）：legacy 队列的 QueuePFN 写法在 QEMU 6.2 上
 * 不会真的激活设备，启动一律带 -global virtio-mmio.force-legacy=false。
 *
 * 一次请求三段描述符：16 字节请求头 → 数据 → 1 字节状态。
 * 这里的数据段一次最多 4 KiB（= AsterFS 一块），所以读一个 40 KiB 文件
 * 只要 10 个请求。
 */
#include "blk.h"
#include "sd.h"
#include "uart.h"

#define VIRTIO_BASE   0x0a000000UL
#define VIRTIO_STRIDE 0x200UL
#define VIRTIO_SLOTS  32

#define R_MAGIC     0x000
#define R_VERSION   0x004
#define R_DEVICEID  0x008
#define R_DFEAT_SEL 0x014
#define R_DFEAT     0x010
#define R_DFEAT_SEL2 0x024
#define R_DFEAT2    0x020
#define R_QSEL      0x030
#define R_QMAX      0x034
#define R_QNUM      0x038
#define R_QREADY    0x044
#define R_QNOTIFY   0x050
#define R_STATUS    0x070
#define R_QDESC_LO  0x080
#define R_QDESC_HI  0x084
#define R_QDRV_LO   0x090
#define R_QDRV_HI   0x094
#define R_QDEV_LO   0x0a0
#define R_QDEV_HI   0x0a4

#define ST_ACK      1u
#define ST_DRIVER   2u
#define ST_FEAT_OK  8u
#define ST_DRIVER_OK 4u

#define DESC_F_NEXT  1u
#define DESC_F_WRITE 2u

#define QSIZE 8

typedef struct {
    uint64_t addr;
    uint32_t len;
    uint16_t flags;
    uint16_t next;
} desc_t;

typedef struct {
    uint16_t flags;
    uint16_t idx;
    uint16_t ring[QSIZE];
    uint16_t used_event;
} avail_t;

typedef struct {
    uint64_t addr;
    uint32_t len;
} used_elem_t;

typedef struct {
    uint16_t flags;
    uint16_t idx;
    used_elem_t ring[QSIZE];
    uint16_t avail_event;
} used_t;

static uint8_t  g_ring[4096] __attribute__((aligned(4096)));
static uint8_t  g_hdr[16]    __attribute__((aligned(16)));
static uint8_t  g_data[4096] __attribute__((aligned(16)));
static uint8_t  g_status     __attribute__((aligned(16)));

static uint64_t g_base;
static uint64_t g_sectors;
static int      g_ready;
static int      g_sd;   /* 1 = 走 SDHCI（树莓派），0 = 走 virtio-blk */
static uint32_t g_reqs;
static uint16_t g_last_used;

static inline uint32_t rd32(uint64_t b, uint32_t o)
{
    return *(volatile uint32_t *)(uintptr_t)(b + o);
}

static inline void wr32(uint64_t b, uint32_t o, uint32_t v)
{
    *(volatile uint32_t *)(uintptr_t)(b + o) = v;
}

static int probe_slot(uint64_t slot)
{
    uint64_t base = VIRTIO_BASE + slot * VIRTIO_STRIDE;
    if (rd32(base, R_MAGIC) != 0x74726976u) return 0;
    uint32_t ver = rd32(base, R_VERSION);
    uint32_t dev = rd32(base, R_DEVICEID);
    if (dev != 2) return 0;
    if (ver != 2) {
        uart_puts("[BLK] 找到 legacy virtio-blk（version 1），modern 队列没配起来"
                  " —— 启动加 -global virtio-mmio.force-legacy=false\n");
        return 0;
    }
    g_base = base;
    return 1;
}

int blk_init(void)
{
    g_base = 0;
    g_ready = 0;
    g_sectors = 0;
    g_reqs = 0;
    g_last_used = 0;

    g_sd = 0;
    int found = 0;
    for (uint64_t i = 0; i < VIRTIO_SLOTS; i++) {
        if (probe_slot(i)) { found = 1; break; }
    }
    if (!found) {
        /* 没有 virtio-blk：树莓派这条线改走 SDHCI，内核就能留在卡上 */
        if (sd_init()) {
            g_sd = 1;
            g_ready = 1;
            g_sectors = sd_sectors();
            uart_print_hex("[BLK] SD 卡扇区数", (uint32_t)g_sectors);
            uart_puts("\n");
            return 1;
        }
        return 0;
    }

    /* 复位 → ACK → DRIVER → 协商特性（一个可选特性都不要）→ FEATURES_OK */
    wr32(g_base, R_STATUS, 0);
    uint32_t st = ST_ACK;
    wr32(g_base, R_STATUS, st);
    st |= ST_DRIVER;
    wr32(g_base, R_STATUS, st);

    wr32(g_base, R_DFEAT_SEL, 0);
    wr32(g_base, R_DFEAT2, 0);
    wr32(g_base, R_DFEAT_SEL2, 1);
    wr32(g_base, R_DFEAT2, 0);

    st |= ST_FEAT_OK;
    wr32(g_base, R_STATUS, st);
    if ((rd32(g_base, R_STATUS) & ST_FEAT_OK) == 0) {
        uart_puts("[BLK] 设备拒绝特性协商\n");
        return 0;
    }

    /* config 空间前 8 字节是容量（扇区数） */
    g_sectors = *(volatile uint64_t *)(uintptr_t)(g_base + 0x100);

    /* 队列 0：desc / avail / used 三块，used 放在 2048 偏移处 */
    desc_t  *desc  = (desc_t *)(void *)g_ring;
    avail_t *avail = (avail_t *)(void *)(g_ring + QSIZE * sizeof(desc_t));
    used_t  *used  = (used_t *)(void *)(g_ring + 2048);

    wr32(g_base, R_QSEL, 0);
    uint32_t qmax = rd32(g_base, R_QMAX);
    if (qmax < QSIZE) {
        uart_puts("[BLK] 队列太短\n");
        return 0;
    }
    wr32(g_base, R_QNUM, QSIZE);

    uint64_t d = (uint64_t)(uintptr_t)desc;
    uint64_t a = (uint64_t)(uintptr_t)avail;
    uint64_t u = (uint64_t)(uintptr_t)used;
    wr32(g_base, R_QDESC_LO, (uint32_t)d);
    wr32(g_base, R_QDESC_HI, (uint32_t)(d >> 32));
    wr32(g_base, R_QDRV_LO, (uint32_t)a);
    wr32(g_base, R_QDRV_HI, (uint32_t)(a >> 32));
    wr32(g_base, R_QDEV_LO, (uint32_t)u);
    wr32(g_base, R_QDEV_HI, (uint32_t)(u >> 32));
    wr32(g_base, R_QREADY, 1);

    st |= ST_DRIVER_OK;
    wr32(g_base, R_STATUS, st);

    g_ready = 1;
    return 1;
}

int      blk_ok(void)      { return g_ready; }
uint64_t blk_sectors(void) { return g_sectors; }
uint32_t blk_requests(void) { return g_reqs; }

/* 读 lba 起的字节到 buf；bytes <= 4096（必须 512 的整数倍时最稳） */
int blk_read(uint64_t lba, void *buf, uint32_t bytes)
{
    if (!g_ready || bytes == 0 || bytes > 4096) return 0;

    if (g_sd) {
        uint8_t *d = (uint8_t *)buf;
        uint32_t left = bytes;
        uint64_t lba_now = lba;
        while (left) {
            if (!sd_read(lba_now, d)) {
                uart_print_hex("[BLK] SD 读失败 lba", lba_now);
                uart_puts("\n");
                return 0;
            }
            uint32_t take = left > 512 ? 512 : left;
            d += take;
            left -= take;
            lba_now++;
        }
        return 1;
    }

    desc_t  *desc  = (desc_t *)(void *)g_ring;
    avail_t *avail = (avail_t *)(void *)(g_ring + QSIZE * sizeof(desc_t));
    used_t  *used  = (used_t *)(void *)(g_ring + 2048);

    /* 请求头：type=0(IN) / reserved / sector */
    *(uint32_t *)(void *)(g_hdr + 0) = 0;
    *(uint32_t *)(void *)(g_hdr + 4) = 0;
    *(uint64_t *)(void *)(g_hdr + 8) = lba;

    g_status = 0xff;

    desc[0].addr  = (uint64_t)(uintptr_t)g_hdr;
    desc[0].len   = 16;
    desc[0].flags = DESC_F_NEXT;
    desc[0].next  = 1;

    desc[1].addr  = (uint64_t)(uintptr_t)g_data;
    desc[1].len   = bytes;
    desc[1].flags = DESC_F_NEXT | DESC_F_WRITE;
    desc[1].next  = 2;

    desc[2].addr  = (uint64_t)(uintptr_t)&g_status;
    desc[2].len   = 1;
    desc[2].flags = DESC_F_WRITE;
    desc[2].next  = 0;

    uint16_t slot = (uint16_t)(avail->idx % QSIZE);
    avail->ring[slot] = 0;
    __asm__ volatile("dsb sy" ::: "memory");
    avail->idx = (uint16_t)(avail->idx + 1);
    __asm__ volatile("dsb sy" ::: "memory");

    wr32(g_base, R_QNOTIFY, 0);

    uint32_t spins = 0;
    while (used->idx == g_last_used) {
        if (++spins > 20000000u) {
            uart_puts("[BLK] 请求超时\n");
            return 0;
        }
        __asm__ volatile("dsb sy" ::: "memory");
    }
    __asm__ volatile("dsb sy" ::: "memory");
    g_last_used = used->idx;

    g_reqs++;
    if (g_status != 0) {
        uart_puts("[BLK] 设备返回错误");
        uart_print_hex(" lba", lba);
        uart_print_hex(" st", g_status);
        uart_puts("\n");
        return 0;
    }

    const uint8_t *s = (const uint8_t *)g_data;
    uint8_t *d = (uint8_t *)buf;
    for (uint32_t i = 0; i < bytes; i++) d[i] = s[i];
    return 1;
}

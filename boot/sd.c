/* Aster Boot — SDHCI（EMMC）只读驱动
 *
 * 引导器原来只有 virtio-blk，所以树莓派那条线只能把内核内嵌在引导器里。
 * 要把内核放到卡上的 AsterFS 分区，引导器必须自己会读 SD 卡。
 *
 * 这里只做轮询 PIO 单块读（CMD17），不做 DMA、不做多块、不写：
 * 引导阶段读的量很小（内核分段 + 目录 + inode），简单比快重要。
 * 寄存器布局照 SDHCI 规范，与 kernel/src/sdhci.rs 同一套序列。
 */
#include "sd.h"
#include "board.h"
#include "uart.h"

#define REG_BLKSIZE   0x04
#define REG_BLKCOUNT  0x06
#define REG_ARG       0x08
#define REG_XFER      0x0C
#define REG_CMD       0x0E
#define REG_RESP0     0x10
#define REG_RESP1     0x14
#define REG_RESP2     0x18
#define REG_RESP3     0x1C
#define REG_BUF       0x20
#define REG_PWRCON    0x29
#define REG_CLKCTL    0x2C
#define REG_TIMEOUT   0x2E
#define REG_SWRST     0x2F
#define REG_NORMAL_INT 0x30
#define REG_ERR_INT   0x32
#define REG_NORMAL_INT_EN 0x34
#define REG_ERR_INT_EN 0x36
#define REG_CAPS      0x40

#define RESP_NONE 0u
#define RESP_R1   1u
#define RESP_R2   2u
#define RESP_R3   3u
#define RESP_R1B  4u

static inline uint32_t rd32(uint64_t b, uint32_t o)
{
    return *(volatile uint32_t *)(uintptr_t)(b + o);
}

static inline uint8_t rd8(uint64_t b, uint32_t o)
{
    return *(volatile uint8_t *)(uintptr_t)(b + o);
}

static inline uint16_t rd16(uint64_t b, uint32_t o)
{
    return *(volatile uint16_t *)(uintptr_t)(b + o);
}

static inline void wr32(uint64_t b, uint32_t o, uint32_t v)
{
    *(volatile uint32_t *)(uintptr_t)(b + o) = v;
}

static inline void wr16(uint64_t b, uint32_t o, uint16_t v)
{
    *(volatile uint16_t *)(uintptr_t)(b + o) = v;
}

static inline void wr8(uint64_t b, uint32_t o, uint8_t v)
{
    *(volatile uint8_t *)(uintptr_t)(b + o) = v;
}

static uint64_t g_base;
static uint32_t g_rca;
static uint64_t g_sectors;
static int      g_ready;
static int      g_high_cap;

static int wait_bit(uint64_t b, uint32_t off, uint32_t mask, int want, uint32_t timeout)
{
    for (uint32_t i = 0; i < timeout; i++) {
        uint32_t v = rd16(b, off);
        if (((v & mask) != 0) == (want != 0)) return 1;
        if (v & 0x8000u) return 0; /* 错误位 */
        __asm__ volatile("dsb sy" ::: "memory");
    }
    return 0;
}

static int cmd(uint64_t b, uint32_t idx, uint32_t arg, uint32_t resp, int data, int read)
{
    wr16(b, REG_NORMAL_INT, 0xffff);
    wr16(b, REG_ERR_INT, 0xffff);
    wr32(b, REG_ARG, arg);

    uint32_t hw, crc = 0, index = 0;
    switch (resp) {
    case RESP_R1:  hw = 2; crc = 1; index = 1; break;
    case RESP_R1B: hw = 3; crc = 1; index = 1; break;
    case RESP_R2:  hw = 1; crc = 1; index = 0; break;
    case RESP_R3:  hw = 2; break;
    default:       hw = 0; break;
    }

    uint32_t cr = (idx << 8) | hw;
    if (crc)   cr |= 0x0008u;
    if (index) cr |= 0x0010u;
    if (data)  cr |= 0x0020u;
    wr16(b, REG_CMD, (uint16_t)cr);

    if (!wait_bit(b, REG_NORMAL_INT, 0x1, 1, 3000000u)) {
        uart_print_hex("[SD] 命令超时 idx", idx);
        uart_print_hex(" int", rd16(b, REG_NORMAL_INT));
        uart_print_hex(" err", rd16(b, REG_ERR_INT));
        uart_puts("\n");
        return 0;
    }
    wr16(b, REG_NORMAL_INT, 0x1);

    if (data) {
        uint32_t mask = read ? 0x20u : 0x10u;
        if (!wait_bit(b, REG_NORMAL_INT, mask, 1, 5000000u)) {
            uart_puts("[SD] 缓冲区就绪超时\n");
            return 0;
        }
        wr16(b, REG_NORMAL_INT, (uint16_t)mask);
    }
    return 1;
}

static int card_init(uint64_t b)
{
    wr8(b, REG_TIMEOUT, 0x0e);
    wr8(b, REG_PWRCON, 0x0f);

    /* 400 kHz 初始时钟 */
    wr16(b, REG_CLKCTL, 0);
    wr16(b, REG_CLKCTL, 0x0001);
    if (!wait_bit(b, REG_CLKCTL, 0x2, 1, 1000000u)) {
        uart_puts("[SD] 内部时钟不稳定\n");
        return 0;
    }
    wr16(b, REG_CLKCTL, 0x0005);

    if (!cmd(b, 0, 0, RESP_NONE, 0, 0)) return 0;

    if (!cmd(b, 8, 0x1aa, RESP_R1, 0, 0)) return 0;

    int ready = 0;
    for (int i = 0; i < 200; i++) {
        if (!cmd(b, 55, 0, RESP_R1, 0, 0)) return 0;
        if (!cmd(b, 41, 0x40ff8000u, RESP_R3, 0, 0)) return 0;
        uint32_t r = rd32(b, REG_RESP0);
        g_high_cap = (r & 0x40000000u) != 0;
        if (r & 0x80000000u) { ready = 1; break; }
    }
    if (!ready) {
        uart_puts("[SD] 卡一直没退出忙状态\n");
        return 0;
    }

    if (!cmd(b, 2, 0, RESP_R2, 0, 0)) return 0;
    if (!cmd(b, 3, 0, RESP_R1, 0, 0)) return 0;
    g_rca = rd32(b, REG_RESP0) >> 16;

    if (!cmd(b, 9, (uint32_t)g_rca << 16, RESP_R2, 0, 0)) return 0;
    uint32_t r0 = rd32(b, REG_RESP0);
    uint32_t r1 = rd32(b, REG_RESP1);
    uint32_t r2 = rd32(b, REG_RESP2);
    uint32_t r3 = rd32(b, REG_RESP3);
    uint8_t csd[16];
    csd[0] = (uint8_t)(r3 >> 16); csd[1] = (uint8_t)(r3 >> 8); csd[2] = (uint8_t)r3;
    csd[3] = (uint8_t)(r2 >> 24); csd[4] = (uint8_t)(r2 >> 16);
    csd[5] = (uint8_t)(r2 >> 8);  csd[6] = (uint8_t)r2;
    csd[7] = (uint8_t)(r1 >> 24); csd[8] = (uint8_t)(r1 >> 16);
    csd[9] = (uint8_t)(r1 >> 8);  csd[10] = (uint8_t)r1;
    csd[11] = (uint8_t)(r0 >> 24); csd[12] = (uint8_t)(r0 >> 16);
    csd[13] = (uint8_t)(r0 >> 8);  csd[14] = (uint8_t)r0;
    csd[15] = 0;

    uint64_t sectors = 0;
    if ((csd[0] >> 6) == 1) {
        uint64_t c_size = ((uint64_t)(csd[7] & 0x03) << 16) |
                          ((uint64_t)csd[8] << 8) | (uint64_t)csd[9];
        sectors = (c_size + 1) * 1024;
    } else {
        uint64_t c_size = ((uint64_t)(csd[6] & 0x03) << 10) |
                          ((uint64_t)csd[7] << 2) | ((uint64_t)(csd[8] >> 6));
        uint64_t c_mult = ((uint64_t)(csd[9] & 0x03) << 1) | ((uint64_t)(csd[10] >> 7));
        uint64_t read_bl = (uint64_t)(csd[5] & 0x0f);
        if (read_bl > 0)
            sectors = (c_size + 1) * (1u << (c_mult + 2)) * ((1u << read_bl) / 512);
    }
    g_sectors = sectors;

    if (!cmd(b, 7, (uint32_t)g_rca << 16, RESP_R1B, 0, 0)) return 0;
    if (!cmd(b, 16, 512, RESP_R1, 0, 0)) return 0;
    wr16(b, REG_BLKSIZE, 512);
    wr16(b, REG_BLKCOUNT, 1);
    return 1;
}

int sd_init(void)
{
    if (ASTER_EMMC_BASE == 0) return 0;
    uint64_t b = ASTER_EMMC_BASE;

    uint32_t caps = rd32(b, REG_CAPS);
    if (caps == 0 || caps == 0xffffffffu) {
        uart_puts("[SD] 读不到 SDHCI 能力寄存器，跳过\n");
        return 0;
    }
    uart_print_hex("[SD] 基址", b);
    uart_print_hex(" caps", caps);
    uart_puts("\n");

    /* 软复位 */
    wr8(b, REG_SWRST, 1);
    for (uint32_t i = 0; i < 1000000u; i++) {
        if ((rd8(b, REG_SWRST) & 1) == 0) break;
        __asm__ volatile("dsb sy" ::: "memory");
    }
    wr16(b, REG_NORMAL_INT_EN, 0xffff);
    wr16(b, REG_ERR_INT_EN, 0xffff);

    if (!card_init(b)) {
        uart_puts("[SD] 卡初始化失败\n");
        return 0;
    }
    g_base = b;
    g_ready = 1;
    uart_print_hex("[SD] 就绪 rca", g_rca);
    uart_print_hex(" sectors", (uint32_t)g_sectors);
    uart_puts("\n");
    return 1;
}

int      sd_ok(void)      { return g_ready; }
uint64_t sd_sectors(void) { return g_sectors; }

int sd_read(uint64_t lba, void *buf)
{
    if (!g_ready) return 0;
    uint64_t b = g_base;

    wr16(b, REG_BLKSIZE, 512);
    wr16(b, REG_BLKCOUNT, 1);
    wr16(b, REG_XFER, 0x0002u | 0x0010u);

    uint32_t arg = g_high_cap ? (uint32_t)lba : (uint32_t)(lba * 512);
    if (!cmd(b, 17, arg, RESP_R1, 1, 1)) return 0;

    uint32_t *out = (uint32_t *)buf;
    for (int i = 0; i < 128; i++) out[i] = rd32(b, REG_BUF);

    if (!wait_bit(b, REG_NORMAL_INT, 0x2, 1, 5000000u)) {
        uart_puts("[SD] 传输完成超时\n");
        return 0;
    }
    wr16(b, REG_NORMAL_INT, 0x2);
    return 1;
}

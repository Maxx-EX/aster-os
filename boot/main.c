/* Aster Boot — 引导主流程
 *
 *   上电
 *    └─ 初始化串口 / 计时器
 *       └─ AVP 三级校验内嵌内核镜像
 *          ├─ 通过 → 3 秒内无人按 B → 载入 0x40400000 → 跳 EL1 进内核
 *          │        按了 B  → 底层模式（Recovery Shell）
 *          └─ 失败 → 强制进入底层模式，绝不放行
 */
#include "uart.h"
#include "verify.h"
#include "image.h"
#include "shell.h"
#include "board.h"
#include "bootinfo.h"
#include "timer.h"
#include "flash.h"
#include "blk.h"
#include "afsro.h"

static struct aster_bootinfo g_bootinfo;

/* AsterFS v0 一个文件最多 10 个直接块 = 40 KiB，所以内核在盘上是一串
 * kernel.0 / kernel.1 ... —— 按序号顺序读到不存在为止，拼到内核载入地址。 */
#define KSEG_MAX 40960u

static int hexval(char c)
{
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

/* 在文本清单里找 key=value 那一行的值 */
static int mfield(const char *buf, uint32_t len, const char *key,
                  const char **val, uint32_t *vlen)
{
    uint32_t k = 0;
    while (key[k]) k++;
    for (uint32_t i = 0; i + k + 1 <= len; i++) {
        if (i != 0 && buf[i - 1] != '\n') continue;
        uint32_t j;
        for (j = 0; j < k; j++) {
            if (buf[i + j] != key[j]) break;
        }
        if (j != k || buf[i + k] != '=') continue;
        uint32_t s = i + k + 1;
        uint32_t e = s;
        while (e < len && buf[e] != '\n') e++;
        *val = buf + s;
        *vlen = e - s;
        return 1;
    }
    return 0;
}

static int parse_hex32(const char *s, uint32_t n, uint8_t out[32])
{
    if (n != 64) return 0;
    for (int i = 0; i < 32; i++) {
        int hi = hexval(s[i * 2]), lo = hexval(s[i * 2 + 1]);
        if (hi < 0 || lo < 0) return 0;
        out[i] = (uint8_t)((hi << 4) | lo);
    }
    return 1;
}

/* 盘上的 manifest.txt → 期望的 hash / mac / chain（AF-11） */
static int disk_manifest(uint8_t h[32], uint8_t m[32], uint8_t c[32], uint32_t *size)
{
    static char buf[2048];
    uint32_t len = 0;
    if (!afsro_read_file("manifest.txt", buf, sizeof(buf) - 1, &len)) return 0;
    buf[len] = 0;

    const char *v;
    uint32_t vl;
    if (!mfield(buf, len, "sha256", &v, &vl) || !parse_hex32(v, vl, h)) return 0;
    if (!mfield(buf, len, "mac", &v, &vl) || !parse_hex32(v, vl, m)) return 0;
    if (!mfield(buf, len, "chain", &v, &vl) || !parse_hex32(v, vl, c)) return 0;
    if (size) {
        *size = 0;
        if (mfield(buf, len, "size", &v, &vl)) {
            for (uint32_t i = 0; i < vl; i++) {
                if (v[i] < '0' || v[i] > '9') break;
                *size = *size * 10 + (uint32_t)(v[i] - '0');
            }
        }
    }
    return 1;
}

/* 内核分段的段数上限。
 * 以前写死 32 段（32 × 40 KiB = 1.25 MiB）—— 内核一旦长过 1.25 MiB，
 * 后面的段直接被丢掉，校验报"分段缺失"，看起来像签名坏了。
 * 现在放到 128 段（5 MiB），并且以"读不到就停"为准，不再靠魔法数字卡死。 */
#define KSEG_MAX_N 128

static uint32_t disk_kernel_total(void)
{
    if (!afsro_ready()) return 0;
    uint32_t total = 0;
    for (int i = 0; i < KSEG_MAX_N; i++) {
        char nm[16];
        const char *base = "kernel.";
        int k;
        for (k = 0; base[k]; k++) nm[k] = base[k];
        if (i >= 10) nm[k++] = (char)('0' + i / 10);
        nm[k++] = (char)('0' + i % 10);
        nm[k] = 0;

        uint32_t n = 0;
        if (!afsro_read_file(nm, (void *)(ASTER_KERNEL_ADDR + total), KSEG_MAX, &n)) break;
        total += n;
        if (n < KSEG_MAX) break;
    }
    return total;
}

static void press_b_window(void)
{
    uart_puts("\n[MENU] 3 秒内按 B 进入底层模式，其余任意键继续启动...\n");
    uint64_t t0 = timer_us();
    while (timer_us() - t0 < 3000000ull) {
        int c = uart_getc();
        if (c < 0) continue;
        if (c == 'b' || c == 'B') {
            uart_puts("[MENU] 用户请求底层模式\n");
            g_bootinfo.trusted = 0;   /* 标记为由用户主动中断 */
            return;
        }
        uart_puts("[MENU] 跳过等待，继续启动\n");
        return;
    }
}

void boot_main(uint64_t dtb)
{
    uart_init();

    uart_puts("\n");
    uart_puts("==================================================\n");
    uart_puts("   ASTER BOOT  v0.2  /  ARM64 原创引导器（独立于镜像发布）\n");
    uart_puts("   Board: "); uart_puts(ASTER_BOARD_NAME); uart_putc('\n');
    uart_puts("==================================================\n");

    /* 磁盘探测：有 virtio-blk 且盘上是 AsterFS，就把根目录列出来（AF-9/AF-10） */
    if (blk_init()) {
        bprintf("[DISK] virtio-blk 就绪  %d 扇区 / %d MiB\n",
                (int)blk_sectors(), (int)(blk_sectors() * 512 / (1024 * 1024)));
        if (afsro_init()) {
            bprintf("[AFS]  AsterFS 挂上  %d 块 x 4 KiB\n", (int)afsro_blocks());
            afsro_list();
            uint32_t sz = 0;
            if (afsro_stat("kernel.0", &sz, 0, 0)) {
                bprintf("[AFS]  kernel.0  %d 字节\n", (int)sz);
            } else {
                uart_puts("[AFS]  根目录里还没有 kernel.0\n");
            }
        } else {
            uart_puts("[AFS]  盘上没有 AsterFS（或者不是 AsterDisk）\n");
        }
    } else {
        uart_puts("[DISK] 没有 virtio-blk 设备\n");
    }

    uart_print_hex("[BOOT] DTB        @ ", dtb);
    if (image_size()) {
        uart_print_hex("[BOOT] Payload    @ ", (uint64_t)image_payload());
        bprintf("[BOOT] Payload len : %d bytes\n", (int)image_size());
        uart_puts("\n[AVP] 开始三级校验（内嵌镜像）...\n");
    } else {
        uart_puts("[BOOT] 本引导器不内嵌内核，启动源只能来自磁盘\n");
    }
    avp_result r = avp_check(image_payload(), image_size());
    if (image_size()) avp_print_report(&r);

    /* AF-10 / AF-11：盘上有 kernel.0..n 就用盘上的镜像，期望值取盘上的 manifest.txt */
    int disk_src = 0;
    uint32_t disk_len = 0;
    avp_result rd = r;
    if (afsro_ready()) {
        uint8_t eh[32], em[32], ec[32];
        uint32_t msize = 0;
        int have_manifest = disk_manifest(eh, em, ec, &msize);
        disk_len = disk_kernel_total();
        if (disk_len) {
            bprintf("\n[BOOT] 从磁盘读内核（分段拼接）  %d bytes\n", (int)disk_len);
            if (have_manifest) {
                uart_puts("[BOOT] 信任根：磁盘 manifest.txt（hash / mac / chain 由签名工具签发）\n");
                if (msize && msize != disk_len) {
                    bprintf("[BOOT] 清单里的 size 是 %d，读到 %d —— 分段缺失\n",
                            (int)msize, (int)disk_len);
                }
                rd = avp_check_with((const void *)ASTER_KERNEL_ADDR, disk_len, eh, em, ec);
            } else {
                uart_puts("[BOOT] 盘上没有 manifest.txt，退回编译期内嵌期望值\n");
                rd = avp_check((const void *)ASTER_KERNEL_ADDR, disk_len);
            }
            avp_print_report(&rd);
            if (rd.trusted) {
                disk_src = 1;
            } else {
                uart_puts("[BOOT] 磁盘内核校验失败，拒绝放行。\n");
            }
        }
    }

    g_bootinfo.magic        = ASTER_BOOT_MAGIC;
    g_bootinfo.dtb          = dtb;
    g_bootinfo.payload_size = disk_src ? disk_len : image_size();
    g_bootinfo.avp_elapsed_us = (uint32_t)r.elapsed_us;
    g_bootinfo.trusted      = (uint32_t)(disk_src || r.trusted);
    for (int i = 0; i < 32; i++) {
        g_bootinfo.image_hash[i] = r.hash[i];
        g_bootinfo.image_mac[i]  = r.mac[i];
        g_bootinfo.ex3[i]        = r.ex3[i];
    }
    if (disk_src) {
        g_bootinfo.payload_base = ASTER_KERNEL_ADDR;
        g_bootinfo.avp_elapsed_us = (uint32_t)rd.elapsed_us;
        for (int i = 0; i < 32; i++) {
            g_bootinfo.image_hash[i] = rd.hash[i];
            g_bootinfo.image_mac[i]  = rd.mac[i];
            g_bootinfo.ex3[i]        = rd.ex3[i];
        }
    }

    if ((image_size() && !r.trusted) || (disk_len && !disk_src)) {
        uart_puts("\n[AVP] 校验未通过，引导器拒绝放行内核。\n");
        shell_run(&r);
        /* shell 明确要求启动时才继续；仍要求校验通过或使用已校验的暂存镜像 */
    } else {
        press_b_window();
        if (!g_bootinfo.trusted) {
            shell_run(&r);
        }
    }

    /* 选择启动源：优先用刷写暂存区里已校验的镜像 */
    const afp_state *s = afp_get_state();
    const void *src = image_payload();
    size_t len = image_size();
    if (g_bootinfo.payload_base == ASTER_KERNEL_ADDR) {
        /* 盘上的 kernel.* 已经直接读进了内核载入地址，不再拷贝 */
        uart_puts("[BOOT] 从磁盘镜像启动\n");
    } else if (g_bootinfo.trusted == 0 && s->staged) {
        src = (const void *)s->addr;
        len = s->size;
        uart_puts("[BOOT] 从 AFP 暂存区启动\n");
    } else {
        src = image_payload();
        len = image_size();
        uart_puts("[BOOT] 从内嵌镜像启动\n");
    }

    if (g_bootinfo.payload_base != ASTER_KERNEL_ADDR) {
        uart_puts("[BOOT] 载入内核 ...\n");
        if (image_load_to(ASTER_KERNEL_ADDR, src, len) != 0) {
            uart_puts("[BOOT] 载入失败，停在此处。\n");
            for (;;) __asm__ volatile("wfe");
        }
    }

    g_bootinfo.payload_base = ASTER_KERNEL_ADDR;
    if (g_bootinfo.payload_size == 0) g_bootinfo.payload_size = len;

    uart_print_hex("[BOOT] Entry      @ ", ASTER_KERNEL_ADDR);
    uart_puts("[BOOT] 跳转到 EL1 ...\n\n");
    timer_spin_ms(20);

    image_jump(ASTER_KERNEL_ADDR, &g_bootinfo);

    /* 正常情况下永远回不到这里 */
    for (;;) __asm__ volatile("wfe");
}

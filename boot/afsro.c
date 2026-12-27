/* Aster Boot — AsterFS 只读解析
 *
 * 引导器只需要能做三件事：认盘、按名字找到 inode、把数据块读进内存。
 * 写、分配、目录增删一概不做 —— 引导器要尽可能小，出错面越小越好。
 *
 * 布局与 kernel/src/disk.rs、kernel/src/afs.rs 一致：
 *   扇区 0   磁盘头 ADSK（crc 覆盖 0..48）
 *   扇区 1   分区表 4 × 64 B（start @ +16，sectors @ +24）
 *   分区内以 4 KiB 为块（8 扇区）：
 *     块 0  超级块 AFS1（blocks @12 / inodes @16 / root @20 / data_start @40 / crc @56）
 *     块 3  inode 表（64 B 一项）
 *     块 7  根目录数据（32 B 一项：name[24] / ino @24 / type @28）
 */
#include "afsro.h"
#include "blk.h"
#include "uart.h"

#define BS      4096u
#define SPB     8u
#define SEC     512u
#define ENT     32u
#define NAME_MAX 24u
#define INODE_SIZE 64u
#define INODE_TABLE 3u
#define NDIRECT 10u

#define T_DIR 2u

static uint8_t g_blk[BS]      __attribute__((aligned(16)));
static uint8_t g_blk2[BS]     __attribute__((aligned(16)));
static uint64_t g_part_lba;
static uint32_t g_root_ino;
static uint32_t g_blocks;
static int g_ready;

static int try_adsk(void);
static int try_mbr(void);
static int mount_at(uint64_t lba);

static uint32_t get32(const uint8_t *b, uint32_t o)
{
    return (uint32_t)b[o] | ((uint32_t)b[o + 1] << 8) |
           ((uint32_t)b[o + 2] << 16) | ((uint32_t)b[o + 3] << 24);
}

static uint16_t get16(const uint8_t *b, uint32_t o)
{
    return (uint16_t)((uint16_t)b[o] | ((uint16_t)b[o + 1] << 8));
}

static uint64_t get64(const uint8_t *b, uint32_t o)
{
    return (uint64_t)get32(b, o) | ((uint64_t)get32(b, o + 4) << 32);
}

static uint32_t crc32(const uint8_t *data, uint32_t n)
{
    uint32_t c = 0xffffffffu;
    for (uint32_t i = 0; i < n; i++) {
        c ^= data[i];
        for (int k = 0; k < 8; k++) {
            c = (c & 1) ? (c >> 1) ^ 0xedb88320u : (c >> 1);
        }
    }
    return ~c;
}

static int read_block(uint32_t b, uint8_t *out)
{
    if (g_blocks && b >= g_blocks) {
        uart_puts("[AFS] 块号越界");
        uart_print_hex(" b", b);
        uart_print_hex(" 上限", g_blocks);
        uart_puts("\n");
        return 0;
    }
    return blk_read(g_part_lba + (uint64_t)b * SPB, out, BS);
}

int afsro_init(void)
{
    g_ready = 0;
    g_part_lba = 0;
    g_root_ino = 0;
    g_blocks = 0;

    if (!blk_ok()) return 0;

    /* 先看 AsterDisk 头（数据盘 / 镜像），没有再退回 MBR 分区表（SD 卡）。 */
    if (try_adsk()) return mount_at(g_part_lba);
    if (!try_mbr()) return 0;
    return mount_at(g_part_lba);
}

/* 扇区 0 是 ADSK 磁盘头时，分区表在扇区 1（每项 64 B，start @ +16） */
static int try_adsk(void)
{
    /* 扇区 0：磁盘头 */
    if (!blk_read(0, g_blk2, SEC)) return 0;
    if (g_blk2[0] != 'A' || g_blk2[1] != 'D' || g_blk2[2] != 'S' || g_blk2[3] != 'K') {
        return 0;
    }
    if (crc32(g_blk2, 48) != get32(g_blk2, 48)) {
        uart_puts("[AFS] 磁盘头 CRC 不符\n");
        return 0;
    }

    /* 扇区 1：分区表，取第一个非空项 */
    if (!blk_read(1, g_blk2, SEC)) return 0;
    for (uint32_t i = 0; i < 4; i++) {
        const uint8_t *p = g_blk2 + i * 64;
        int empty = 1;
        for (uint32_t k = 0; k < 8; k++) {
            if (p[k]) { empty = 0; break; }
        }
        if (empty) continue;
        if (crc32(p, 60) != get32(p, 60)) continue;
        g_part_lba = get64(p, 16);
        break;
    }
    return g_part_lba != 0;
}

/* 扇区 0 是 MBR 时：p2（type 0x83）就是 AsterFS，p2 的 LBA0 直接是 AFS 超级块 */
static int try_mbr(void)
{
    if (!blk_read(0, g_blk2, SEC)) return 0;
    if (g_blk2[510] != 0x55 || g_blk2[511] != 0xAA) return 0;

    uint64_t chosen = 0;
    for (uint32_t i = 0; i < 4; i++) {
        const uint8_t *p = g_blk2 + 446 + i * 16;
        uint8_t type = p[4];
        uint64_t lba = (uint64_t)get32(p, 8);
        if (lba == 0) continue;
        if (type == 0x83) { chosen = lba; break; }
        if (type == 0xAF || type == 0x7F) { chosen = lba; }
    }
    if (chosen == 0) return 0;
    g_part_lba = chosen;
    return 1;
}

static int mount_at(uint64_t lba)
{
    g_part_lba = lba;
    g_ready = 0;

    /* 块 0：超级块 */
    if (!read_block(0, g_blk)) return 0;
    if (g_blk[0] != 'A' || g_blk[1] != 'F' || g_blk[2] != 'S' || g_blk[3] != '1') {
        return 0;
    }
    if (crc32(g_blk, 56) != get32(g_blk, 56)) {
        uart_puts("[AFS] 超级块 CRC 不符\n");
        return 0;
    }
    g_root_ino = get32(g_blk, 20);
    g_blocks   = get32(g_blk, 12);

    g_ready = 1;
    return 1;
}

int afsro_ready(void) { return g_ready; }
uint32_t afsro_blocks(void) { return g_blocks; }

/* 读 inode：inode 表从块 3 起，每块 64 项 */
static int inode_load(uint32_t ino, afsro_inode *out)
{
    if (ino >= 256) return 0;
    uint32_t blk = INODE_TABLE + ino / 64;
    if (!read_block(blk, g_blk)) return 0;
    const uint8_t *p = g_blk + (ino % 64) * INODE_SIZE;
    out->ino = ino;
    out->typ = get16(p, 0);
    out->mode = get16(p, 2);
    out->size = get32(p, 4);
    out->parent = get32(p, 8);
    for (uint32_t i = 0; i < NDIRECT; i++) {
        out->blocks[i] = get32(p, 16 + i * 4);
    }
    return out->typ != 0;
}

/* 在目录里找名字（目录项跨块也照 size 一项项算） */
static int dir_find(const afsro_inode *d, const char *name, uint32_t *ino, uint16_t *typ)
{
    uint32_t nent = d->size / ENT;
    uint32_t len = 0;
    while (name[len]) len++;

    for (uint32_t i = 0; i < nent; i++) {
        uint32_t byte = i * ENT;
        uint32_t bi = byte / BS;
        if (bi >= NDIRECT || d->blocks[bi] == 0) return 0;
        if (!read_block(d->blocks[bi], g_blk)) return 0;
        const uint8_t *e = g_blk + (byte % BS);
        uint32_t nm = 0;
        while (nm < NAME_MAX && e[nm] && e[nm] != 0) nm++;
        if (nm != len) continue;
        int same = 1;
        for (uint32_t k = 0; k < len; k++) {
            if (e[k] != (uint8_t)name[k]) { same = 0; break; }
        }
        if (!same) continue;
        *ino = get32(e, 24);
        *typ = get16(e, 28);
        return 1;
    }
    return 0;
}

/* 相对根目录解析（引导器只认一级路径） */
static int lookup(const char *name, afsro_inode *out)
{
    if (!g_ready) return 0;
    afsro_inode root;
    if (!inode_load(g_root_ino, &root)) return 0;
    uint32_t ino = 0;
    uint16_t typ = 0;
    if (!dir_find(&root, name, &ino, &typ)) return 0;
    if (!inode_load(ino, out)) return 0;
    return 1;
}

int afsro_stat(const char *name, uint32_t *size, uint32_t *ino, uint16_t *typ)
{
    afsro_inode f;
    if (!lookup(name, &f)) return 0;
    if (size) *size = f.size;
    if (ino) *ino = f.ino;
    if (typ) *typ = f.typ;
    return 1;
}

/* 把整个文件读到 dst（最大 max 字节，超过报错而不是截断） */
int afsro_read_file(const char *name, void *dst, uint32_t max, uint32_t *out_len)
{
    afsro_inode f;
    if (!lookup(name, &f)) return 0;
    if (f.typ == T_DIR) return 0;
    if (f.size > max) {
        uart_puts("[AFS] 文件超过缓冲上限\n");
        return 0;
    }

    uint8_t *d = (uint8_t *)dst;
    uint32_t done = 0;
    for (uint32_t bi = 0; bi < NDIRECT && done < f.size; bi++) {
        uint32_t b = f.blocks[bi];
        if (b == 0) break;
        uint32_t n = f.size - done;
        if (n > BS) n = BS;
        if (!read_block(b, g_blk)) return 0;
        for (uint32_t k = 0; k < n; k++) d[done + k] = g_blk[k];
        done += n;
    }
    if (out_len) *out_len = done;
    return done == f.size;
}

/* 根目录列表，给启动日志用 */
int afsro_list(void)
{
    afsro_inode root;
    if (!inode_load(g_root_ino, &root)) return 0;
    uint32_t nent = root.size / ENT;
    uart_puts("[AFS] 根目录 ");
    bprintf("%d", (int)nent);
    uart_puts(" 项\n");
    for (uint32_t i = 0; i < nent; i++) {
        uint32_t byte = i * ENT;
        uint32_t bi = byte / BS;
        if (bi >= NDIRECT || root.blocks[bi] == 0) break;
        if (!read_block(root.blocks[bi], g_blk)) break;
        const uint8_t *e = g_blk + (byte % BS);
        char nm[25];
        uint32_t k = 0;
        for (; k < NAME_MAX && e[k]; k++) nm[k] = (char)e[k];
        nm[k] = 0;
        uart_puts("       ");
        uart_puts(nm);
        uart_puts("\tino=");
        bprintf("%d", (int)get32(e, 24));
        uart_puts("\ttype=");
        bprintf("%d", (int)get16(e, 28));
        uart_puts("\n");
    }
    return 1;
}

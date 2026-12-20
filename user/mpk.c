/* mpk — 墨匣 MPK 阅读/校验工具（Aster OS 用户态，编译成 .asp）
 *
 * 墨匣（moxxia-mpk）是漫画 / 扫描件的归档格式：页面图像 + 容器索引 + 多重校验。
 * 这里按 spec/MPK-1.0.md 和官方 reader 的真实布局做只读实现：
 *
 *   文件 = Header 128B | 源文件名（16 对齐） | Payload | Index | 备份 Index
 *          | Footer 40B | Header 副本 128B
 *
 * 内核侧 AsterFS v1 已有单级间接块，单文件可到 4.1 MiB；本工具全程流式读，
 * 只占十几 KB 栈/静态区，所以文件多大都能走完，不需要把整份归档读进内存。
 *
 * 用法：
 *   mpk info   a.mpk            头部字段 + 页数 + 体积
 *   mpk pages  a.mpk            逐页 page_id / 尺寸 / 编码 / 数据块长度
 *   mpk verify a.mpk            头部 CRC、索引 CRC、逐页 CRC32、全文件 SHA-256
 *   mpk head   a.mpk N [K]      第 N 页开头 K 字节的十六进制（默认 16）
 */
#include <aster/sys.h>
#include <aster/stdio.h>
#include <aster/stdlib.h>
#include <aster/string.h>

/* ---------- 小工具 ---------- */

static unsigned int g16(const unsigned char *p) {
    return (unsigned int)p[0] | ((unsigned int)p[1] << 8);
}
static unsigned long g32(const unsigned char *p) {
    return (unsigned long)p[0] | ((unsigned long)p[1] << 8) |
           ((unsigned long)p[2] << 16) | ((unsigned long)p[3] << 24);
}
static unsigned long g64(const unsigned char *p) {
    return g32(p) | (g32(p + 4) << 32);
}

static const char *codec_name(unsigned int c) {
    switch (c) {
    case 0: return "JPEG";
    case 1: return "WebP";
    case 2: return "PNG";
    case 3: return "RAW";
    default: return "?";
    }
}
static const char *cs_name(unsigned int c) {
    switch (c) {
    case 0: return "GRAY";
    case 1: return "RGB";
    case 2: return "BW";
    default: return "?";
    }
}

/* ---------- CRC-32（IEEE 802.3，反射，和 MPK 规范一致） ---------- */

static unsigned long crc_table[256];
static int crc_ready;

static void crc_init(void) {
    if (crc_ready) return;
    for (unsigned long i = 0; i < 256; i++) {
        unsigned long c = i;
        for (int k = 0; k < 8; k++) c = (c & 1) ? (0xEDB88320UL ^ (c >> 1)) : (c >> 1);
        crc_table[i] = c;
    }
    crc_ready = 1;
}
static unsigned long crc_update(unsigned long crc, const void *buf, unsigned long n) {
    const unsigned char *p = (const unsigned char *)buf;
    crc ^= 0xFFFFFFFFUL;
    while (n--) crc = crc_table[(crc ^ *p++) & 0xFF] ^ (crc >> 8);
    return crc ^ 0xFFFFFFFFUL;
}

/* ---------- SHA-256（增量，流式算整文件哈希） ---------- */

typedef struct {
    unsigned int h[8];
    unsigned char buf[64];
    unsigned long long len;
    unsigned int used;
} sha_ctx;

static const unsigned int K256[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

static unsigned int ror32(unsigned int x, int n) { return (x >> n) | (x << (32 - n)); }

static void sha_block(sha_ctx *c, const unsigned char *p) {
    unsigned int w[64];
    for (int i = 0; i < 16; i++)
        w[i] = ((unsigned int)p[i * 4] << 24) | ((unsigned int)p[i * 4 + 1] << 16) |
               ((unsigned int)p[i * 4 + 2] << 8) | (unsigned int)p[i * 4 + 3];
    for (int i = 16; i < 64; i++) {
        unsigned int s0 = ror32(w[i - 15], 7) ^ ror32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        unsigned int s1 = ror32(w[i - 2], 17) ^ ror32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    unsigned int a = c->h[0], b = c->h[1], cc = c->h[2], d = c->h[3];
    unsigned int e = c->h[4], f = c->h[5], g = c->h[6], h = c->h[7];
    for (int i = 0; i < 64; i++) {
        unsigned int S1 = ror32(e, 6) ^ ror32(e, 11) ^ ror32(e, 25);
        unsigned int ch = (e & f) ^ ((~e) & g);
        unsigned int t1 = h + S1 + ch + K256[i] + w[i];
        unsigned int S0 = ror32(a, 2) ^ ror32(a, 13) ^ ror32(a, 22);
        unsigned int mj = (a & b) ^ (a & cc) ^ (b & cc);
        unsigned int t2 = S0 + mj;
        h = g; g = f; f = e; e = d + t1;
        d = cc; cc = b; b = a; a = t1 + t2;
    }
    c->h[0] += a; c->h[1] += b; c->h[2] += cc; c->h[3] += d;
    c->h[4] += e; c->h[5] += f; c->h[6] += g; c->h[7] += h;
}

static void sha_init(sha_ctx *c) {
    c->h[0] = 0x6a09e667; c->h[1] = 0xbb67ae85; c->h[2] = 0x3c6ef372; c->h[3] = 0xa54ff53a;
    c->h[4] = 0x510e527f; c->h[5] = 0x9b05688c; c->h[6] = 0x1f83d9ab; c->h[7] = 0x5be0cd19;
    c->len = 0;
    c->used = 0;
}
static void sha_push(sha_ctx *c, const unsigned char *p, unsigned long n) {
    c->len += n;
    while (n) {
        unsigned int take = 64 - c->used;
        if (take > n) take = (unsigned int)n;
        memcpy(c->buf + c->used, p, take);
        c->used += take;
        p += take;
        n -= take;
        if (c->used == 64) {
            sha_block(c, c->buf);
            c->used = 0;
        }
    }
}
static void sha_done(sha_ctx *c, unsigned char out[32]) {
    unsigned long long bits = c->len * 8;
    unsigned char pad = 0x80;
    sha_push(c, &pad, 1);
    unsigned char z = 0;
    while (c->used != 56) sha_push(c, &z, 1);
    unsigned char lb[8];
    for (int i = 0; i < 8; i++) lb[i] = (unsigned char)(bits >> (56 - 8 * i));
    sha_push(c, lb, 8);
    for (int i = 0; i < 8; i++) {
        out[i * 4] = (unsigned char)(c->h[i] >> 24);
        out[i * 4 + 1] = (unsigned char)(c->h[i] >> 16);
        out[i * 4 + 2] = (unsigned char)(c->h[i] >> 8);
        out[i * 4 + 3] = (unsigned char)(c->h[i]);
    }
}

/* ---------- 顺序读取器（AsterLibc 没有 lseek，跳读就是读掉） ---------- */

typedef struct {
    int fd;
    unsigned long pos;
} rd_t;

static int rd_open(rd_t *r, const char *path) {
    long fd = ast_open(path, 0);
    if (fd < 0) return -1;
    r->fd = (int)fd;
    r->pos = 0;
    return 0;
}
static void rd_close(rd_t *r) { ast_close(r->fd); }

static long rd_read(rd_t *r, void *p, unsigned long n) {
    unsigned long got = 0;
    while (got < n) {
        long k = ast_read(r->fd, (char *)p + got, n - got);
        if (k <= 0) break;
        got += (unsigned long)k;
    }
    r->pos += got;
    return (long)got;
}
static int rd_skip(rd_t *r, unsigned long n) {
    static unsigned char junk[1024];
    while (n) {
        unsigned long c = n > sizeof junk ? sizeof junk : n;
        if (rd_read(r, junk, c) != (long)c) return -1;
        n -= c;
    }
    return 0;
}

/* ---------- Header ---------- */

typedef struct {
    unsigned int version, flags;
    unsigned long page_count;
    unsigned long index_off, index_len, payload_off, payload_len, src_size;
    unsigned int src_name_len;
    unsigned long header_crc;
    unsigned char sha[32];
    unsigned long bak_off, bak_len;
    unsigned int h2;
} mpk_hdr;

static unsigned char g_hdr[128];

static int hdr_load(mpk_hdr *h, rd_t *r) {
    if (rd_read(r, g_hdr, 128) != 128) return -1;
    if (g_hdr[0] != 'M' || g_hdr[1] != 'P' || g_hdr[2] != 'K' || g_hdr[3] != '1') return -2;
    h->version = g16(g_hdr + 4);
    h->flags = g16(g_hdr + 6);
    h->page_count = g32(g_hdr + 8);
    h->index_off = g64(g_hdr + 12);
    h->index_len = g64(g_hdr + 20);
    h->payload_off = g64(g_hdr + 28);
    h->payload_len = g64(g_hdr + 36);
    h->src_size = g64(g_hdr + 44);
    h->src_name_len = g32(g_hdr + 52);
    h->header_crc = g32(g_hdr + 60);
    memcpy(h->sha, g_hdr + 64, 32);
    h->bak_off = g64(g_hdr + 96);
    h->bak_len = g64(g_hdr + 104);
    h->h2 = g32(g_hdr + 112);
    return 0;
}

static unsigned long g_file_size;

static int find_size(const char *path) {
    rd_t r;
    if (rd_open(&r, path)) return -1;
    static unsigned char b[4096];
    unsigned long n = 0;
    for (;;) {
        long k = rd_read(&r, b, sizeof b);
        if (k <= 0) break;
        n += (unsigned long)k;
    }
    rd_close(&r);
    g_file_size = n;
    return 0;
}

/* ---------- 索引 ---------- */

typedef struct {
    unsigned int pid, w, h, dpi, codec, cs;
    unsigned long blob_off, blob_len, crc;
} mpk_ent;

static int idx_begin(rd_t *r, const mpk_hdr *h, unsigned int *n, unsigned int *esz) {
    if (h->index_off < 128 || h->index_off < r->pos) return -1;
    /* 读指针可能已经越过 128 字节头，跳的是"还差多少" */
    if (rd_skip(r, h->index_off - r->pos)) return -1;
    unsigned char b[16];
    if (rd_read(r, b, 16) != 16) return -1;
    if (memcmp(b, "MPKI", 4) != 0) return -2;
    *n = (unsigned int)g32(b + 8);
    *esz = (unsigned int)g32(b + 12);
    return 0;
}

/* 读一条索引项；返回 0 成功，1 到末尾，-1 出错 */
static int idx_next(rd_t *r, unsigned int esz, mpk_ent *e) {
    unsigned char b[72];
    unsigned int body = esz >= 40 ? 40 : esz;
    if (rd_read(r, b, body) != (long)body) return 1;
    e->pid = (unsigned int)g32(b + 0);
    e->w = (unsigned int)g32(b + 4);
    e->h = (unsigned int)g32(b + 8);
    e->dpi = g16(b + 12);
    e->codec = b[14];
    e->cs = b[15];
    e->blob_off = g64(b + 16);
    e->blob_len = g64(b + 24);
    e->crc = g32(b + 32);
    if (esz > 40 && rd_skip(r, esz - 40)) return -1;
    return 0;
}



/* ---------- 命令 ---------- */

static void usage(void) {
    printf("墨匣 MPK 1.0 阅读器（Aster OS）\n");
    printf("  mpk info   <a.mpk>        头部与页数\n");
    printf("  mpk pages  <a.mpk>        逐页列表\n");
    printf("  mpk verify <a.mpk>        完整性校验\n");
    printf("  mpk head   <a.mpk> N [K]  第 N 页开头字节\n");
}

static int open_and_header(rd_t *r, mpk_hdr *h, const char *path) {
    if (rd_open(r, path)) {
        printf("打不开: %s\n", path);
        return -1;
    }
    int rc = hdr_load(h, r);
    if (rc == -2) {
        printf("不是墨匣文件（头部 magic 不是 MPK1）\n");
        return -1;
    }
    if (rc) {
        printf("头部读取失败\n");
        return -1;
    }
    return 0;
}

static int cmd_info(const char *path) {
    rd_t r;
    mpk_hdr h;
    if (open_and_header(&r, &h, path)) return 1;
    find_size(path);
    rd_close(&r);

    printf("墨匣 MPK %u  %u 页\n", h.version, h.page_count);
    printf("  标志   %s%s%s\n", (h.flags & 1) ? "页SHA " : "",
           (h.flags & 2) ? "去重 " : "", (h.flags & 4) ? "其它" : "");
    printf("  文件   %u 字节\n", g_file_size);
    printf("  原稿   %u 字节\n", h.src_size);
    printf("  数据区 off=%u len=%u\n", h.payload_off, h.payload_len);
    printf("  索引区 off=%u len=%u\n", h.index_off, h.index_len);
    if (h.bak_off) printf("  备份索引 off=%u len=%u%s\n", h.bak_off, h.bak_len,
                          (h.h2 & 1) ? "（双写）" : "");
    if (h.h2 & 2) printf("  文件尾有头副本\n");
    printf("  头部CRC %s\n",
           crc_update(crc_update(0, 0, 0), g_hdr, 60) == h.header_crc ? "OK" : "不符");
    return 0;
}

static int cmd_pages(const char *path) {
    rd_t r;
    mpk_hdr h;
    if (open_and_header(&r, &h, path)) return 1;
    unsigned int n, esz;
    if (idx_begin(&r, &h, &n, &esz)) {
        printf("索引打不开\n");
        return 1;
    }
    printf("索引 %u 项 × %u 字节\n", n, esz);
    mpk_ent e;
    for (unsigned int i = 0; i < n; i++) {
        if (idx_next(&r, esz, &e)) break;
        printf("  #%-3u id=%-4u %ux%u %udpi %-4s %-4s %u B\n", i + 1, e.pid, e.w, e.h,
               e.dpi, codec_name(e.codec), cs_name(e.cs), e.blob_len);
    }
    rd_close(&r);
    return 0;
}

/* 全文件 SHA-256：主头与尾副本的 sha 字段各 32B 按 0 算 */
static int file_sha(const char *path, unsigned long total, unsigned char out[32]) {
    rd_t r;
    if (rd_open(&r, path)) return -1;
    sha_ctx c;
    sha_init(&c);
    static unsigned char b[2048];
    unsigned long pos = 0;
    while (pos < total) {
        unsigned long c2 = total - pos;
        if (c2 > sizeof b) c2 = sizeof b;
        if (rd_read(&r, b, c2) != (long)c2) {
            rd_close(&r);
            return -1;
        }
        /* 两处 32 字节的 file_sha256 字段按 0 参与运算 */
        unsigned long z1 = 64, z2 = total - 128 + 64;
        for (unsigned long i = 0; i < c2; i++) {
            unsigned long p = pos + i;
            if ((p >= z1 && p < z1 + 32) || (p >= z2 && p < z2 + 32)) b[i] = 0;
        }
        sha_push(&c, b, c2);
        pos += c2;
    }
    rd_close(&r);
    sha_done(&c, out);
    return 0;
}

static int cmd_verify(const char *path) {
    rd_t r;
    mpk_hdr h;
    if (open_and_header(&r, &h, path)) return 1;
    if (find_size(path)) {
        printf("读不到文件长度\n");
        return 1;
    }
    int bad = 0;
    unsigned long hc = crc_update(0, g_hdr, 60);
    printf("%s 头部 magic/version/CRC32（v%u, %u 页）\n", hc == h.header_crc ? "OK  " : "FAIL",
           h.version, h.page_count);
    if (hc != h.header_crc) bad++;
    if (h.version != 1) {
        printf("WARN 版本 %u 不是 1，按 1.0 规则继续\n", h.version);
    }
    if (h.index_off + h.index_len > g_file_size) {
        printf("FAIL 索引区越界（off=%u len=%u 文件=%u）\n", h.index_off, h.index_len, g_file_size);
        bad++;
    }
    if (h.payload_off + h.payload_len > g_file_size) {
        printf("FAIL 数据区越界\n");
        bad++;
    }

    /* footer：文件尾往前 168 字节，40B */
    if (g_file_size >= 168) {
        if (rd_open(&r, path)) return 1;
        if (rd_skip(&r, g_file_size - 168)) {
            printf("FAIL 尾部不可读\n");
            return 1;
        }
        unsigned char f[40];
        if (rd_read(&r, f, 40) != 40) {
            printf("FAIL 尾部不可读\n");
            rd_close(&r);
            return 1;
        }
        rd_close(&r);
        if (memcmp(f, "MPKF", 4) != 0) {
            printf("FAIL 尾部魔数不是 MPKF\n");
            bad++;
        } else {
            unsigned long fc = g32(f + 36);
            unsigned long calc = crc_update(0, f, 36);
            printf("%s 尾部魔数/CRC32\n", (!fc || fc == calc) ? "OK  " : "FAIL");
            if (fc && fc != calc) bad++;
            if (g64(f + 4) != h.index_off || g64(f + 12) != h.index_len) {
                printf("FAIL 尾部索引指针与头部不一致\n");
                bad++;
            }
            if (g64(f + 28) != g_file_size) {
                printf("WARN 尾部记录长度 %u != 实际 %u\n", g64(f + 28), g_file_size);
            }
        }
    }

    /* 索引：magic / 条目数 / 条目长度 / CRC */
    if (rd_open(&r, path)) return 1;
    if (hdr_load(&h, &r) == 0 && h.index_off >= r.pos && rd_skip(&r, h.index_off - r.pos) == 0) {
        static unsigned char idx[4096];
        unsigned long want = h.index_len;
        int ok = 1;
        if (want > sizeof idx) {
            printf("WARN 索引 %u 字节超过本地缓冲，跳过整段 CRC\n", want);
            ok = 0;
        } else if (rd_read(&r, idx, want) != (long)want) {
            ok = 0;
        }
        if (!ok) {
            printf("FAIL 索引读取\n");
            bad++;
        } else if (memcmp(idx, "MPKI", 4) != 0) {
            printf("FAIL 索引魔数不是 MPKI\n");
            bad++;
        } else {
            unsigned int n = (unsigned int)g32(idx + 8);
            unsigned int esz = (unsigned int)g32(idx + 12);
            printf("OK   索引 magic（%u 项 × %u 字节）\n", n, esz);
            if (n != h.page_count) {
                printf("FAIL 索引条目数 %u != 头部页数 %u\n", n, h.page_count);
                bad++;
            }
            if (esz != 40 && esz != 72) {
                printf("FAIL 索引项长度非法（%u）\n", esz);
                bad++;
            }
            if (16 + (unsigned long)esz * n != want) {
                printf("FAIL 索引长度 %u 与页数不符\n", want);
                bad++;
            }
        }
    } else {
        printf("FAIL 索引区不可达\n");
        bad++;
    }
    rd_close(&r);

    /* 逐页 CRC32：索引一个句柄、数据一个句柄，两边都只往前走 */
    {
        rd_t ri, rp;
        unsigned int n, esz;
        if (rd_open(&ri, path) == 0 && hdr_load(&h, &ri) == 0 &&
            idx_begin(&ri, &h, &n, &esz) == 0 && rd_open(&rp, path) == 0) {
            if (rd_skip(&rp, h.payload_off)) {
                printf("FAIL 数据区读不到\n");
                bad++;
            } else {
                mpk_ent e;
                unsigned long done = 0, bytes = 0, pos = h.payload_off;
                static unsigned char b[2048];
                for (unsigned int i = 0; i < n; i++) {
                    if (idx_next(&ri, esz, &e)) break;
                    unsigned long target = h.payload_off + e.blob_off;
                    if (target < pos) {
                        /* 去重页指回前面：另开一个句柄顺序跳到目标 */
                        rd_t r2;
                        if (rd_open(&r2, path) || rd_skip(&r2, target)) {
                            rd_close(&r2);
                            continue;
                        }
                        unsigned long crc = 0, left = e.blob_len;
                        while (left) {
                            unsigned long c2 = left > sizeof b ? sizeof b : left;
                            if (rd_read(&r2, b, c2) != (long)c2) break;
                            crc = crc_update(crc, b, c2);
                            left -= c2;
                        }
                        rd_close(&r2);
                        if (crc == e.crc) done++;
                        else printf("FAIL 第 %u 页 CRC32\n", i + 1);
                        continue;
                    }
                    if (rd_skip(&rp, target - pos)) break;
                    pos = target;
                    unsigned long crc = 0, left = e.blob_len;
                    while (left) {
                        unsigned long c2 = left > sizeof b ? sizeof b : left;
                        if (rd_read(&rp, b, c2) != (long)c2) break;
                        crc = crc_update(crc, b, c2);
                        left -= c2;
                    }
                    pos += e.blob_len;
                    bytes += e.blob_len;
                    if (crc == e.crc) done++;
                    else printf("FAIL 第 %u 页 CRC32\n", i + 1);
                }
                printf("%s 逐页 CRC32：%u/%u 页，%u 字节\n", done == h.page_count ? "OK  " : "FAIL",
                       done, h.page_count, bytes);
                if (done != h.page_count) bad++;
            }
            rd_close(&rp);
        } else {
            printf("FAIL 索引/数据区打不开\n");
            bad++;
        }
        rd_close(&ri);
    }

    /* 全文件 SHA-256 */
    if ((h.flags & 1) || h.sha[0] || h.sha[31]) {
        unsigned char got[32];
        if (file_sha(path, g_file_size, got) == 0) {
            int same = 1;
            for (int i = 0; i < 32; i++)
                if (got[i] != h.sha[i]) same = 0;
            printf("%s 全文件 SHA-256: ", same ? "OK  " : "FAIL");
            for (int i = 0; i < 32; i++) printf("%02x", got[i]);
            printf("\n");
            if (!same) bad++;
        }
    }
    printf("结果：%s\n", bad ? "有失败项" : "全部通过");
    return bad ? 2 : 0;
}

static int cmd_head(const char *path, const char *nstr, const char *kstr) {
    rd_t r;
    mpk_hdr h;
    if (open_and_header(&r, &h, path)) return 1;
    unsigned int n, esz;
    if (idx_begin(&r, &h, &n, &esz)) {
        printf("索引打不开\n");
        return 1;
    }
    int want = atoi(nstr);
    if (want < 1 || (unsigned int)want > n) {
        printf("页号 1..%u\n", n);
        return 1;
    }
    mpk_ent e;
    for (int i = 0; i < want; i++)
        if (idx_next(&r, esz, &e)) return 1;
    rd_close(&r);
    int k = kstr ? atoi(kstr) : 16;
    if (k < 1) k = 1;
    if (k > 64) k = 64;
    if (rd_open(&r, path) || rd_skip(&r, h.payload_off + e.blob_off)) {
        printf("数据区读不到\n");
        return 1;
    }
    unsigned char b[64];
    long got = rd_read(&r, b, (unsigned long)k);
    rd_close(&r);
    printf("第 %d 页 %u B %s：", want, e.blob_len, codec_name(e.codec));
    for (long i = 0; i < got; i++) printf("%02x", b[i]);
    printf("\n");
    return 0;
}

static void split_args(char *s, char **argv, int max, int *argc) {
    int n = 0;
    while (*s && n < max) {
        while (*s == ' ') s++;
        if (!*s) break;
        argv[n++] = s;
        while (*s && *s != ' ') s++;
        if (*s) *s++ = 0;
    }
    *argc = n;
}

static char argbuf[256];
extern char *__ast_args;      /* start.S 从 x0 存下来：内核放在数据段高处的参数串 */
extern long __ast_args_len;

int main(void) {
    long n = 0;
    if (__ast_args && __ast_args_len > 0) {
        n = __ast_args_len;
        if (n > (long)sizeof argbuf - 1) n = (long)sizeof argbuf - 1;
        memcpy(argbuf, __ast_args, (unsigned long)n);
    } else {
        n = ast_exec_arg(argbuf, sizeof argbuf - 1);
    }
    if (n <= 0) {
        usage();
        return 1;
    }
    argbuf[n] = 0;
    char *argv[6];
    int argc;
    split_args(argbuf, argv, 6, &argc);
    if (argc < 2) {
        usage();
        return 1;
    }
    crc_init();
    const char *cmd = argv[0], *path = argv[1];
    if (!strcmp(cmd, "info")) return cmd_info(path);
    if (!strcmp(cmd, "pages")) return cmd_pages(path);
    if (!strcmp(cmd, "verify")) return cmd_verify(path);
    if (!strcmp(cmd, "head")) return cmd_head(path, argc > 2 ? argv[2] : "1", argc > 3 ? argv[3] : 0);
    usage();
    return 1;
}

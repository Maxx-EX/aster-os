/* ld-aster.so —— EL0 里的动态链接器本体（P4-6 收口）
 *
 * 分工：内核只干"物理"三件事——
 *   1063 stage(path)  把 .so 原文摊到 0x44452000（用户可读）
 *   1064 map(slot)    按槽铺页、把 PT_LOAD 内容拷进去（代码页暂时 RW+X）
 *   1068 protect(slot) 链接完把代码页收回 RO+X
 * 剩下的全在这里：解析 ELF、算 delta、自己打 RELATIVE / GLOB_DAT / JUMP_SLOT、
 * 自己登记导出。跨库符号通过 1066 问内核（内核把各槽登记的表合起来查）。
 *
 * 坐标约定：库按 0x44425000 链，装进槽 k 平移 k*0xB000；本函数拿到的 base
 * 就是槽的代码基址（0x44425000 + k*0xB000）。
 */
typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned short u16;
typedef unsigned char u8;

static inline long sc1(long n, long a) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8) : "memory");
    return x0;
}
static inline long sc3(long n, long a, long b, long c) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a;
    register long x1 __asm__("x1") = b;
    register long x2 __asm__("x2") = c;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2) : "memory");
    return x0;
}

#define S_STAGE 1063
#define S_MAP 1064
#define S_EXPORT 1065
#define S_FIND 1066
#define S_UNMAP 1067
#define S_PROT 1068

#define LOADBUF 0x44452000UL

/* ELF 常量 */
#define PT_LOAD 1
#define PT_DYNAMIC 2
#define PF_X 1
#define DT_NULL 0
#define DT_HASH 4
#define DT_STRTAB 5
#define DT_SYMTAB 6
#define DT_RELA 7
#define DT_RELASZ 8
#define DT_RELAENT 9
#define DT_STRSZ 10
#define DT_SYMENT 11
#define DT_PLTRELSZ 2
#define DT_PLTREL 20
#define DT_JMPREL 23
#define R_ABS64 257
#define R_GLOB_DAT 1025
#define R_JUMP_SLOT 1026
#define R_RELATIVE 1027

static u16 r16(const u8 *b, u64 o) { return *(const u16 *)(b + o); }
static u32 r32(const u8 *b, u64 o) { return *(const u32 *)(b + o); }
static u64 r64(const u8 *b, u64 o) { return *(const u64 *)(b + o); }

static int is_elf64(const u8 *b) {
    return r32(b, 0) == 0x464c457f && b[4] == 2 && b[5] == 1 && r16(b, 0x12) == 183;
}

/* vaddr → 文件偏移（只认 PT_LOAD 覆盖到的） */
static long v2o(const u8 *b, u64 va) {
    u64 phoff = r64(b, 0x20), phnum = r16(b, 0x38), esz = r16(b, 0x36);
    for (u64 i = 0; i < phnum; i++) {
        const u8 *p = b + phoff + i * esz;
        if (r32(p, 0) != PT_LOAD) continue;
        u64 pv = r64(p, 16), po = r64(p, 8), pf = r64(p, 24);
        if (va >= pv && va < pv + pf) return (long)(po + (va - pv));
    }
    return -1;
}

/* 链接基址：最小的可执行 PT_LOAD 的 vaddr */
static u64 link_base(const u8 *b) {
    u64 phoff = r64(b, 0x20), phnum = r16(b, 0x38), esz = r16(b, 0x36);
    u64 best = ~0UL;
    for (u64 i = 0; i < phnum; i++) {
        const u8 *p = b + phoff + i * esz;
        if (r32(p, 0) != PT_LOAD) continue;
        u64 pv = r64(p, 16), pm = r64(p, 32);
        if ((r32(p, 4) & PF_X) && pm && pv && pv < best) best = pv;
    }
    return best;
}

struct Dyn {
    u64 rela, relasz, relaent, jmprel, pltrelsz, pltrel;
    u64 symtab, strtab, strsz, syment, hash;
};

static int read_dyn(const u8 *b, struct Dyn *d) {
    u64 phoff = r64(b, 0x20), phnum = r16(b, 0x38), esz = r16(b, 0x36);
    u64 doff = 0, dsz = 0;
    for (u64 i = 0; i < phnum; i++) {
        const u8 *p = b + phoff + i * esz;
        if (r32(p, 0) == PT_DYNAMIC) {
            doff = r64(p, 8);
            dsz = r64(p, 24);
        }
    }
    if (!dsz) return -1;
    for (u64 o = doff; o + 16 <= doff + dsz; o += 16) {
        u64 tag = r64(b, o), val = r64(b, o + 8);
        switch (tag) {
        case DT_NULL: return 0;
        case DT_RELA: d->rela = val; break;
        case DT_RELASZ: d->relasz = val; break;
        case DT_RELAENT: d->relaent = val; break;
        case DT_JMPREL: d->jmprel = val; break;
        case DT_PLTRELSZ: d->pltrelsz = val; break;
        case DT_PLTREL: d->pltrel = val; break;
        case DT_SYMTAB: d->symtab = val; break;
        case DT_STRTAB: d->strtab = val; break;
        case DT_STRSZ: d->strsz = val; break;
        case DT_SYMENT: d->syment = val; break;
        case DT_HASH: d->hash = val; break;
        default: break;
        }
    }
    return 0;
}

static u32 sym_count(const u8 *b, const struct Dyn *d) {
    if (d->hash) {
        long o = v2o(b, d->hash);
        if (o >= 0) return r32(b, (u64)o + 4); /* nchain */
    }
    if (d->strtab > d->symtab && d->syment)
        return (u32)((d->strtab - d->symtab) / d->syment);
    return 0;
}

static const char *sym_name(const u8 *b, const struct Dyn *d, u32 idx) {
    long so = v2o(b, d->symtab);
    long sto = v2o(b, d->strtab);
    if (so < 0 || sto < 0) return 0;
    u64 e = (u64)so + (u64)idx * (d->syment ? d->syment : 24);
    return (const char *)(b + (u64)sto + r32(b, e));
}

/* 打一条重定位表。返回跳过的条数，-1 = 表不可用 */
static int do_rela(const u8 *b, const struct Dyn *d, u64 va, u64 sz, u64 ent, u64 delta,
                   u32 *relative, u32 *glob, u32 *jump) {
    if (!sz || !ent) return 0;
    long o = v2o(b, va);
    if (o < 0) return -1;
    int skipped = 0;
    for (u64 i = 0; i < sz / ent; i++) {
        const u8 *r = b + (u64)o + i * ent;
        u64 off = r64(r, 0), info = r64(r, 8), add = r64(r, 16);
        u32 type = (u32)(info & 0xffffffffUL);
        u32 sym = (u32)(info >> 32);
        if (type == R_RELATIVE) {
            *(u64 *)(off + delta) = add + delta;
            (*relative)++;
        } else if (type == R_GLOB_DAT || type == R_JUMP_SLOT || type == R_ABS64) {
            u64 s = 0;
            if (sym) {
                long so = v2o(b, d->symtab);
                u64 e = (u64)so + (u64)sym * (d->syment ? d->syment : 24);
                u16 shndx = r16(b, e + 6);
                u64 val = r64(b, e + 8);
                const char *nm = sym_name(b, d, sym);
                if (shndx) s = val + delta;
                else if (nm && nm[0]) s = (u64)sc1(S_FIND, (long)nm);
            }
            if (!s) {
                skipped++;
                continue;
            }
            if (type == R_ABS64) *(u64 *)(off + delta) = s + add;
            else *(u64 *)(off + delta) = s;
            if (type == R_JUMP_SLOT) (*jump)++;
            else (*glob)++;
        }
    }
    return skipped;
}

static int reg_exports(const u8 *b, const struct Dyn *d, u64 delta, int slot) {
    u32 n = sym_count(b, d);
    long so = v2o(b, d->symtab);
    if (so < 0 || !n) return 0;
    int added = 0;
    for (u32 i = 1; i < n && i < 512; i++) {
        u64 e = (u64)so + (u64)i * (d->syment ? d->syment : 24);
        u16 shndx = r16(b, e + 6);
        u8 info = b[e + 4];
        u8 bind = (u8)(info >> 4);
        u64 val = r64(b, e + 8);
        if (!shndx || !val || bind == 0) continue; /* LOCAL / 未定义跳过 */
        const char *nm = sym_name(b, d, i);
        if (!nm || !nm[0]) continue;
        if (sc3(S_EXPORT, slot, (long)nm, (long)(val + delta)) == 1) added++;
    }
    return added;
}

/* 核心：对一个已经 map 好的槽做链接。返回重定位条数，负数 = 失败 */
static int ld_link(int slot, const u8 *b, u64 base) {
    if (!is_elf64(b)) return -1;
    u64 lb = link_base(b);
    if (lb == ~0UL) return -2;
    u64 delta = base - lb;
    struct Dyn d;
    d.rela = d.relasz = d.relaent = d.jmprel = d.pltrelsz = d.pltrel = 0;
    d.symtab = d.strtab = d.strsz = d.syment = d.hash = 0;
    if (read_dyn(b, &d) < 0) return -3;
    if (!d.symtab || !d.strtab) return -4;

    u32 relative = 0, glob = 0, jump = 0;
    int sk = 0;
    sk += do_rela(b, &d, d.rela, d.relasz, d.relaent ? d.relaent : 24, delta, &relative, &glob,
                  &jump);
    sk += do_rela(b, &d, d.jmprel, d.pltrelsz, 24, delta, &relative, &glob, &jump);
    int ex = reg_exports(b, &d, delta, slot);
    (void)sk;
    (void)ex;
    return (int)(relative + glob + jump);
}

/* ---------------- 导出给用户程序用的接口 ---------------- */
static int ld_tag = 0x1D07;
int *ld_ptr = &ld_tag;

/* 自检：内核把本库装载进槽时打的那条 RELATIVE 必须让 ld_ptr 指回 ld_tag */
int ld_selfcheck(void) { return ld_ptr == &ld_tag ? *ld_ptr : -1; }

long ld_stage(const char *path) { return sc1(S_STAGE, (long)path); }
long ld_find(const char *name) { return sc1(S_FIND, (long)name); }
long ld_unmap(int slot) { return sc1(S_UNMAP, (long)slot); }

/* 一次装完：stage → map → 链接 → 收回 RO+X。返回重定位条数（>0 成功） */
int ld_load(int slot, const char *path) {
    long n = ld_stage(path);
    if (n <= 0) return -1;
    long base = sc1(S_MAP, (long)slot);
    if (base <= 0) return -2;
    int r = ld_link(slot, (const u8 *)LOADBUF, (u64)base);
    sc1(S_PROT, (long)slot);
    return r;
}

/* 只重跑链接（镜像已经 stage + map 过） */
int ld_link_again(int slot) {
    long base = (long)(0x44425000UL + (u64)slot * 0xB000UL);
    int r = ld_link(slot, (const u8 *)LOADBUF, (u64)base);
    sc1(S_PROT, (long)slot);
    return r;
}

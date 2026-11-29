// Aster Kernel — 动态链接器 ld-aster（P4-6）
//
// 内核内建的链接器，不是 EL0 里的一个 .so：库要装进"当前任务的页表"、
// 重定位要写进目标页，这两件事只有内核能干。名字叫 ld-aster.so 是历史约定
// （发行包里脚本仍按这个名字找它）。
//
// 支持的 ELF 动态段（PT_DYNAMIC）标签：
//   DT_NEEDED / DT_STRTAB / DT_STRSZ / DT_SYMTAB / DT_SYMENT
//   DT_RELA / DT_RELASZ / DT_RELAENT / DT_RELACOUNT
//   DT_JMPREL / DT_PLTRELSZ / DT_PLTREL / DT_HASH
// 支持的重定位：
//   R_AARCH64_RELATIVE      (1027)  *(r_offset) = r_addend
//   R_AARCH64_GLOB_DAT      (1025)  *(r_offset) = S
//   R_AARCH64_JUMP_SLOT     (1026)  *(r_offset) = S
//   R_AARCH64_ABS64         (257)   *(r_offset) = S + r_addend
//
// 约定：库与主程序都用固定链接地址（.so 的 text 0x4442_5000、data 0x4442_8000），
// 所以重定位里的 base 是 0：RELATIVE 直接写 addend 就对了。这是"地址固定、
// 内容可重定位"的做法，不追求 ASLR。

use crate::mmu;
use crate::mmu::Space;

pub const PT_LOAD: u32 = 1;
pub const PT_DYNAMIC: u32 = 2;
pub const PT_INTERP: u32 = 3;
pub const PF_X: u32 = 1;

const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const DT_PLTRELSZ: u64 = 2;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_RELAENT: u64 = 9;
const DT_STRSZ: u64 = 10;
const DT_SYMENT: u64 = 11;
const DT_HASH: u64 = 4;
const DT_PLTREL: u64 = 20;
const DT_JMPREL: u64 = 23;
const DT_RELACOUNT: u64 = 0x6fff_fff9;

const R_AARCH64_ABS64: u32 = 257;
const R_AARCH64_GLOB_DAT: u32 = 1025;
const R_AARCH64_JUMP_SLOT: u32 = 1026;
const R_AARCH64_RELATIVE: u32 = 1027;

#[derive(Clone, Copy)]
struct Phdr {
    typ: u32,
    off: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    flags: u32,
}

fn rd16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rd64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7],
    ])
}

fn phdrs(bytes: &[u8], out: &mut [Phdr; 8]) -> Result<usize, &'static str> {
    if bytes.len() < 64 || rd32(bytes, 0) != 0x464C_457F {
        return Err("不是 ELF");
    }
    let phoff = rd64(bytes, 32) as usize;
    let phentsize = rd16(bytes, 54) as usize;
    let phnum = rd16(bytes, 56) as usize;
    if phentsize < 56 || phoff + phnum * phentsize > bytes.len() {
        return Err("程序头表越界");
    }
    let n = phnum.min(out.len());
    for i in 0..n {
        let o = phoff + i * phentsize;
        out[i] = Phdr {
            typ: rd32(bytes, o),
            off: rd64(bytes, o + 8),
            vaddr: rd64(bytes, o + 16),
            filesz: rd64(bytes, o + 32),
            memsz: rd64(bytes, o + 40),
            flags: rd32(bytes, o + 4),
        };
    }
    Ok(n)
}

fn find_seg(ps: &[Phdr], n: usize, va: u64) -> Option<Phdr> {
    for p in &ps[..n] {
        if p.typ == PT_LOAD && va >= p.vaddr && va < p.vaddr + p.memsz {
            return Some(*p);
        }
    }
    None
}

// ------------------------------ 装载 .so ------------------------------

pub struct SoLoad {
    pub pages: u32,
    pub text_end: u64,
    pub data_end: u64,
    /// 链接基址到实际槽基址的平移量（槽 0 时为 0）
    pub delta: u64,
}

pub fn load_so(sp: &mut Space, bytes: &[u8], slot: usize) -> Result<SoLoad, &'static str> {
    load_so_ex(sp, bytes, slot, false)
}

/// writable=true：代码页先给 RW+X，留给 EL0 链接器打 .got.plt 补丁，
/// 链接完再由 mmu::protect_lib_slot 收回 RO+X。
pub fn load_so_ex(
    sp: &mut Space,
    bytes: &[u8],
    slot: usize,
    writable: bool,
) -> Result<SoLoad, &'static str> {
    if slot >= mmu::user_va::LIB_SLOTS {
        return Err("库槽号越界");
    }
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    let n = phdrs(bytes, &mut ps)?;
    // 链接基址：最小可执行 PT_LOAD 的 vaddr（库脚本里是 0x4442_5000）
    let mut link_base = u64::MAX;
    for p in &ps[..n] {
        if p.typ == PT_LOAD && p.memsz != 0 && p.flags & PF_X != 0 && p.vaddr != 0 {
            link_base = link_base.min(p.vaddr);
        }
    }
    if link_base == u64::MAX {
        return Err("库没有可执行段（链接时要 -shared）");
    }
    let (slot_text, slot_data) = mmu::user_va::lib_slot(slot);
    let delta = slot_text.wrapping_sub(link_base);
    let slot_end = slot_data + (mmu::user_va::LIB_DATA_MAX - mmu::user_va::LIB_DATA);

    let mut pages = 0u32;
    let mut text_end = slot_text;
    let mut data_end = slot_data;
    let mut have_dyn = false;

    for p in &ps[..n] {
        if p.typ == PT_DYNAMIC {
            have_dyn = true;
        }
        if p.typ != PT_LOAD || p.memsz == 0 {
            continue;
        }
        // 链接器有时会带一段 vaddr=0 的"ELF 头段"（filesz 几百字节），不参与映射
        if p.vaddr == 0 && p.filesz <= 0x1000 {
            continue;
        }
        let va0 = p.vaddr.wrapping_add(delta);
        if va0 < slot_text || va0.saturating_add(p.memsz) > slot_end {
            return Err("库段放不进本槽（槽 0 0x44425000 / 槽 1 0x44430000，各 44 KiB）");
        }
        let exec = p.flags & PF_X != 0;
        let np = ((p.memsz + 0xFFF) >> 12) as u64;
        for i in 0..np {
            let va = va0 + i * 0x1000;
            let pa = mmu::map_lib_page_ex(sp, va, exec, writable).ok_or("库区页帧耗尽")?;
            let start = i * 0x1000;
            let flen = p.filesz.saturating_sub(start).min(0x1000) as usize;
            let zlen = p.memsz.saturating_sub(start).min(0x1000) as usize - flen;
            unsafe {
                let d = pa as *mut u8;
                if flen > 0 {
                    core::ptr::copy_nonoverlapping(
                        bytes.as_ptr().add(p.off as usize + start as usize),
                        d,
                        flen,
                    );
                }
                core::ptr::write_bytes(d.add(flen), 0, zlen);
                core::arch::asm!("dc cvau, {}", in(reg) pa);
            }
            pages += 1;
        }
        if exec {
            text_end = text_end.max(va0 + p.memsz);
        } else {
            data_end = data_end.max(va0 + p.memsz);
        }
    }
    if !have_dyn {
        return Err("库没有 PT_DYNAMIC（链接时要 -shared）");
    }
    mmu::grow_lib_vma(sp, 3 + slot * 2, text_end);
    mmu::grow_lib_vma(sp, 4 + slot * 2, data_end);
    unsafe {
        core::arch::asm!("dsb ish", "isb");
    }
    Ok(SoLoad { pages, text_end, data_end, delta })
}

// ------------------------------ 解析 .dynamic ------------------------------

#[derive(Default, Clone, Copy)]
struct DynInfo {
    rela: u64,
    relasz: u64,
    relaent: u64,
    jmprel: u64,
    pltrelsz: u64,
    pltrel_kind: u64,
    symtab: u64,
    strtab: u64,
    strsz: u64,
    syment: u64,
    hash: u64,
    relacount: u64,
}

fn dynamic(bytes: &[u8], ps: &[Phdr], n: usize) -> Result<Option<(DynInfo, Phdr)>, &'static str> {
    let mut seg = None;
    for p in &ps[..n] {
        if p.typ == PT_DYNAMIC {
            seg = Some(*p);
            break;
        }
    }
    let seg = match seg {
        Some(s) => s,
        None => return Ok(None),
    };
    let mut info = DynInfo::default();
    let mut o = seg.off as usize;
    let end = o + seg.filesz as usize;
    while o + 16 <= end && o + 16 <= bytes.len() {
        let tag = rd64(bytes, o);
        let val = rd64(bytes, o + 8);
        match tag {
            DT_NULL => break,
            DT_RELA => info.rela = val,
            DT_RELASZ => info.relasz = val,
            DT_RELAENT => info.relaent = val,
            DT_JMPREL => info.jmprel = val,
            DT_PLTRELSZ => info.pltrelsz = val,
            DT_PLTREL => info.pltrel_kind = val,
            DT_SYMTAB => info.symtab = val,
            DT_STRTAB => info.strtab = val,
            DT_STRSZ => info.strsz = val,
            DT_SYMENT => info.syment = val,
            DT_HASH => info.hash = val,
            DT_RELACOUNT => info.relacount = val,
            _ => {}
        }
        o += 16;
    }
    Ok(Some((info, seg)))
}

/// 从 .strtab 里取名字（跨文件偏移用 PT_LOAD 段换算）
fn dyn_name(bytes: &[u8], ps: &[Phdr], n: usize, strtab: u64, off: u64) -> &'static str {
    let seg = match find_seg(ps, n, strtab) {
        Some(s) => s,
        None => return "",
    };
    let base = (strtab - seg.vaddr + seg.off) as usize + off as usize;
    if base >= bytes.len() {
        return "";
    }
    let mut e = base;
    while e < bytes.len() && bytes[e] != 0 {
        e += 1;
    }
    unsafe {
        core::mem::transmute::<&str, &'static str>(
            core::str::from_utf8_unchecked(&bytes[base..e]),
        )
    }
}

/// 第一个 DT_NEEDED 的库名（例如 "libast.so"）
pub fn needed(bytes: &[u8]) -> Option<&'static str> {
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    let n = phdrs(bytes, &mut ps).ok()?;
    let (info, seg) = dynamic(bytes, &ps, n).ok()??;
    let mut o = seg.off as usize;
    let end = o + seg.filesz as usize;
    while o + 16 <= end && o + 16 <= bytes.len() {
        let tag = rd64(bytes, o);
        let val = rd64(bytes, o + 8);
        if tag == DT_NULL {
            break;
        }
        if tag == DT_NEEDED {
            return Some(dyn_name(bytes, &ps, n, info.strtab, val));
        }
        o += 16;
    }
    None
}

/// 有没有动态段（有就说明是 PIE/共享库，需要链接）
pub fn has_dynamic(bytes: &[u8]) -> bool {
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    match phdrs(bytes, &mut ps) {
        Ok(n) => dynamic(bytes, &ps, n).ok().flatten().is_some(),
        Err(_) => false,
    }
}

fn sym_count(bytes: &[u8], ps: &[Phdr], n: usize, info: &DynInfo) -> usize {
    if info.hash != 0 {
        if let Some(s) = find_seg(ps, n, info.hash) {
            let o = (info.hash - s.vaddr + s.off) as usize;
            if o + 8 <= bytes.len() {
                return rd32(bytes, o + 4) as usize; // nchain
            }
        }
    }
    0
}

/// 在第 i 个符号表里按 st_name 找到符号值（st_value，固定链接下就是绝对地址）
fn sym_value(bytes: &[u8], ps: &[Phdr], n: usize, info: &DynInfo, idx: usize) -> Option<u64> {
    let ent = if info.syment == 0 { 24 } else { info.syment as usize };
    let seg = find_seg(ps, n, info.symtab)?;
    let base = (info.symtab - seg.vaddr + seg.off) as usize;
    let o = base + idx * ent;
    if o + 24 > bytes.len() {
        return None;
    }
    Some(rd64(bytes, o + 8))
}

fn sym_name(bytes: &[u8], ps: &[Phdr], n: usize, info: &DynInfo, idx: usize) -> &'static str {
    let ent = if info.syment == 0 { 24 } else { info.syment as usize };
    let seg = match find_seg(ps, n, info.symtab) {
        Some(s) => s,
        None => return "",
    };
    let base = (info.symtab - seg.vaddr + seg.off) as usize;
    let o = base + idx * ent;
    if o + 4 > bytes.len() {
        return "";
    }
    let name_off = rd32(bytes, o);
    dyn_name(bytes, ps, n, info.strtab, name_off as u64)
}

/// 在其它库里查同名导出符号（返回 st_value）
fn lookup_in(libs: &[&[u8]], name: &str) -> Option<u64> {
    if name.is_empty() {
        return None;
    }
    for lib in libs {
        let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
        let n = phdrs(lib, &mut ps).ok()?;
        let (info, _) = dynamic(lib, &ps, n).ok()??;
        let cnt = sym_count(lib, &ps, n, &info);
        let limit = if cnt > 0 && cnt < 4096 { cnt } else { 256 };
        for i in 1..limit {
            if sym_name(lib, &ps, n, &info, i) == name {
                let v = sym_value(lib, &ps, n, &info, i)?;
                if v != 0 {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// 对外：在一个已装载模块的 .dynsym 里按名字查导出符号（返回绝对地址）
pub fn lookup(bytes: &[u8], name: &str) -> Option<u64> {
    lookup_in(&[bytes], name)
}

// ---------------------- 跨库导出表（GLOB_DAT / JUMP_SLOT 解析用） ----------------------
// 每个装进来的库把 STB_GLOBAL 的 FUNC/OBJECT 记进这张表，后装的库就能
// 解析到先装库里的符号 —— 这就是"两个 .so 同时驻留 + 互相调用"的基础。

const EXPORT_MAX: usize = 96;
static mut EXPORT_NAME: [&'static str; EXPORT_MAX] = [""; EXPORT_MAX];
static mut EXPORT_ADDR: [u64; EXPORT_MAX] = [0; EXPORT_MAX];
static mut EXPORT_SLOT: [u8; EXPORT_MAX] = [0; EXPORT_MAX];
static mut EXPORT_N: usize = 0;

/// 地址空间换了（新任务 / exec）就整表清空，免得把上一个任务的库地址带过来
pub fn clear_exports() {
    unsafe {
        EXPORT_N = 0;
    }
}

/// 卸载/覆盖某个槽时，把该槽的导出项作废
pub fn drop_slot_exports(slot: u8) {
    unsafe {
        let mut i = 0;
        while i < EXPORT_N {
            if EXPORT_SLOT[i] == slot {
                EXPORT_NAME[i] = "";
                EXPORT_ADDR[i] = 0;
            }
            i += 1;
        }
    }
}

pub fn export_count() -> usize {
    unsafe { EXPORT_N }
}

fn push_export(name: &'static str, addr: u64, slot: u8) {
    if name.is_empty() || addr == 0 {
        return;
    }
    unsafe {
        let mut i = 0;
        while i < EXPORT_N {
            if EXPORT_NAME[i] == name && EXPORT_SLOT[i] == slot {
                EXPORT_ADDR[i] = addr;
                return;
            }
            i += 1;
        }
        if EXPORT_N < EXPORT_MAX {
            let k = EXPORT_N;
            EXPORT_NAME[k] = name;
            EXPORT_ADDR[k] = addr;
            EXPORT_SLOT[k] = slot;
            EXPORT_N = k + 1;
        }
    }
}

/// 遍历 .dynsym，把有值的全局符号记进导出表（地址已按槽平移）
pub fn register_exports(bytes: &[u8], delta: u64, slot: u8) -> usize {
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    let n = match phdrs(bytes, &mut ps) {
        Ok(n) => n,
        Err(_) => return 0,
    };
    let (info, _) = match dynamic(bytes, &ps, n) {
        Ok(Some(x)) => x,
        _ => return 0,
    };
    let cnt = sym_count(bytes, &ps, n, &info);
    let limit = if cnt > 0 && cnt < 4096 { cnt } else { 256 };
    let mut added = 0usize;
    for i in 1..limit {
        let nm = sym_name(bytes, &ps, n, &info, i);
        if nm.is_empty() {
            continue;
        }
        if let Some(v) = sym_value(bytes, &ps, n, &info, i) {
            if v != 0 {
                push_export(nm, v.wrapping_add(delta), slot);
                added += 1;
            }
        }
    }
    added
}

/// 按名字在某个槽的导出里查
pub fn find_in_slot(slot: u8, name: &str) -> Option<u64> {
    if name.is_empty() {
        return None;
    }
    unsafe {
        let mut i = 0;
        while i < EXPORT_N {
            if EXPORT_SLOT[i] == slot && EXPORT_ADDR[i] != 0 && EXPORT_NAME[i] == name {
                return Some(EXPORT_ADDR[i]);
            }
            i += 1;
        }
    }
    None
}

/// 跨所有已装库查（后装的优先看自己的槽，这里按登记顺序先到先得）
pub fn find_any(name: &str) -> Option<u64> {
    if name.is_empty() {
        return None;
    }
    unsafe {
        let mut i = 0;
        while i < EXPORT_N {
            if EXPORT_ADDR[i] != 0 && EXPORT_NAME[i] == name {
                return Some(EXPORT_ADDR[i]);
            }
            i += 1;
        }
    }
    None
}

#[derive(Default, Clone, Copy)]
pub struct LinkStats {
    pub rel_relative: u32,
    pub rel_glob: u32,
    pub rel_jump: u32,
    pub skipped: u32,
}

fn write_u64(sp: &mut Space, va: u64, val: u64) -> Result<(), &'static str> {
    let pa = mmu::va_to_pa(sp, va).ok_or("重定位目标页没映射")?;
    let o = (va & 0xFFF) as usize;
    unsafe { core::ptr::write_volatile((pa as *mut u8).add(o) as *mut u64, val) };
    Ok(())
}

fn apply_rela(
    sp: &mut Space,
    bytes: &[u8],
    ps: &[Phdr],
    n: usize,
    info: &DynInfo,
    va: u64,
    size: u64,
    libs: &[&[u8]],
    delta: u64,
    st: &mut LinkStats,
) -> Result<(), &'static str> {
    if va == 0 || size == 0 {
        return Ok(());
    }
    let seg = find_seg(ps, n, va).ok_or("RELA 表不在 PT_LOAD 里")?;
    let ent = if info.relaent == 0 { 24 } else { info.relaent as usize };
    let base = (va - seg.vaddr + seg.off) as usize;
    let cnt = (size as usize) / ent;
    for i in 0..cnt {
        let o = base + i * ent;
        if o + 24 > bytes.len() {
            break;
        }
        let r_off = rd64(bytes, o);
        let r_info = rd64(bytes, o + 8);
        let add = rd64(bytes, o + 16);
        let typ = (r_info & 0xFFFF_FFFF) as u32;
        let sym = (r_info >> 32) as usize;
        match typ {
            R_AARCH64_RELATIVE => {
                // 装进非零槽时，写入目标与 addend 都要按槽基址平移
                write_u64(sp, r_off.wrapping_add(delta), add.wrapping_add(delta))?;
                st.rel_relative += 1;
            }
            R_AARCH64_GLOB_DAT | R_AARCH64_JUMP_SLOT => {
                let name = sym_name(bytes, ps, n, info, sym);
                // 查找顺序：已装载库的导出表（跨库）→ 附加模块 → 本库自身
                let v = if let Some(v) = find_any(name) {
                    v
                } else if let Some(v) = lookup_in(libs, name) {
                    v
                } else {
                    sym_value(bytes, ps, n, info, sym).map_or(0, |x| x.wrapping_add(delta))
                };
                if v == 0 {
                    // 没装依赖库时先跳过（装齐后重打一遍就能接上），不整库失败
                    st.skipped += 1;
                    continue;
                }
                write_u64(sp, r_off.wrapping_add(delta), v)?;
                if typ == R_AARCH64_JUMP_SLOT {
                    st.rel_jump += 1;
                } else {
                    st.rel_glob += 1;
                }
            }
            R_AARCH64_ABS64 => {
                let v = sym_value(bytes, ps, n, info, sym)
                    .map_or(0, |x| x.wrapping_add(delta))
                    .wrapping_add(add);
                write_u64(sp, r_off.wrapping_add(delta), v)?;
                st.rel_glob += 1;
            }
            _ => st.skipped += 1,
        }
    }
    Ok(())
}

/// 主入口：给一个已装好的镜像（库或主程序）打重定位。
/// libs 是可用来解析 GLOB_DAT/JUMP_SLOT 的其它模块（按顺序查符号）。
pub fn relocate(
    sp: &mut Space,
    bytes: &[u8],
    libs: &[&[u8]],
    delta: u64,
) -> Result<LinkStats, &'static str> {
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    let n = phdrs(bytes, &mut ps)?;
    let (info, _) = match dynamic(bytes, &ps, n)? {
        Some(x) => x,
        None => return Ok(LinkStats::default()),
    };
    let mut st = LinkStats::default();
    apply_rela(sp, bytes, &ps, n, &info, info.rela, info.relasz, libs, delta, &mut st)?;
    if info.jmprel != 0 && info.pltrelsz != 0 {
        // PLT 重定位：PLTREL=DT_RELA(7) 才按 Rela 处理；DT_REL(17) 不支持
        if info.pltrel_kind == 7 || info.pltrel_kind == 0 {
            apply_rela(sp, bytes, &ps, n, &info, info.jmprel, info.pltrelsz, libs, delta, &mut st)?;
        }
    }
    unsafe {
        core::arch::asm!("dsb ish", "isb");
    }
    Ok(st)
}

/// 诊断用：把动态段里几个关键值打出来（命令 dyn info 用）
pub fn dump(bytes: &[u8]) -> [u64; 6] {
    let mut ps = [Phdr { typ: 0, off: 0, vaddr: 0, filesz: 0, memsz: 0, flags: 0 }; 8];
    let n = match phdrs(bytes, &mut ps) {
        Ok(n) => n,
        Err(_) => return [0; 6],
    };
    match dynamic(bytes, &ps, n) {
        Ok(Some((i, _))) => [
            i.rela,
            i.relasz,
            i.jmprel,
            i.pltrelsz,
            i.symtab,
            i.relacount,
        ],
        _ => [0; 6],
    }
}

// -------------------- EL0 链接器的导出表（P4-6 收口） --------------------
//
// 内核装载的库走上面那张 &'static str 表；EL0 里的 ld-aster.so 自己装的库
// 名字是用户态内存里的字节，不能变成 &'static str，所以用一块定长字节表。
// 1066（export_find）两张表都查，先看 EL0 表（后装的优先）。

const EL_MAX: usize = 128;
const EL_NLEN: usize = 24;
static mut EL_NAME: [[u8; EL_NLEN]; EL_MAX] = [[0; EL_NLEN]; EL_MAX];
static mut EL_ADDR: [u64; EL_MAX] = [0; EL_MAX];
static mut EL_SLOT: [u8; EL_MAX] = [0; EL_MAX];
static mut EL_N: usize = 0;

pub fn el_clear_all() {
    unsafe {
        EL_N = 0;
    }
}

pub fn el_clear_slot(slot: u8) {
    unsafe {
        let mut i = 0;
        while i < EL_N {
            if EL_SLOT[i] == slot {
                EL_ADDR[i] = 0;
                EL_NAME[i] = [0; EL_NLEN];
            }
            i += 1;
        }
    }
}

pub fn el_add(slot: u8, name: &[u8], addr: u64) -> bool {
    if name.is_empty() || name.len() > EL_NLEN || addr == 0 {
        return false;
    }
    unsafe {
        let mut i = 0;
        while i < EL_N {
            if EL_SLOT[i] == slot && &EL_NAME[i][..name.len()] == name && EL_NAME[i][name.len()] == 0 {
                EL_ADDR[i] = addr;
                return true;
            }
            i += 1;
        }
        if EL_N >= EL_MAX {
            return false;
        }
        let k = EL_N;
        EL_NAME[k] = [0; EL_NLEN];
        EL_NAME[k][..name.len()].copy_from_slice(name);
        EL_ADDR[k] = addr;
        EL_SLOT[k] = slot;
        EL_N = k + 1;
        true
    }
}

pub fn el_find(name: &[u8]) -> Option<u64> {
    if name.is_empty() {
        return None;
    }
    unsafe {
        let mut i = EL_N;
        while i > 0 {
            i -= 1;
            if EL_ADDR[i] != 0
                && EL_NAME[i].len() >= name.len()
                && &EL_NAME[i][..name.len()] == name
                && EL_NAME[i][name.len()] == 0
            {
                return Some(EL_ADDR[i]);
            }
        }
    }
    None
}

pub fn el_count() -> usize {
    unsafe { EL_N }
}

/// 1066：先 EL0 表，再内核表
pub fn resolve(name: &[u8]) -> Option<u64> {
    if let Some(a) = el_find(name) {
        return Some(a);
    }
    match core::str::from_utf8(name) {
        Ok(s) => find_any(s),
        Err(_) => None,
    }
}

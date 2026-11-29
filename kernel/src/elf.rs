// Aster Kernel — ELF64 加载器（阶段四 P4-1）
//
// 只认 AArch64 / 小端 / 64 位 / ET_EXEC 或 ET_DYN（PIE 也按绝对地址装）。
// 这一版刻意只支持「一个可执行段、落在用户代码页、不超过 4 KiB」——
// 先把解析和装载链打通，多段映射留给 P4-2 的 AddressSpace。
// 碰到多段不会瞎装：把段表打印出来，明确报错。

pub const PT_LOAD: u32 = 1;
pub const PF_X: u32 = 1;
pub const PF_W: u32 = 2;
pub const PF_R: u32 = 4;

pub const EM_AARCH64: u16 = 183;

#[derive(Clone, Copy)]
pub struct Seg {
    pub off: u64,
    pub vaddr: u64,
    pub filesz: u64,
    pub memsz: u64,
    pub flags: u32,
    pub align: u64,
}

impl Seg {
    pub const EMPTY: Seg = Seg {
        off: 0,
        vaddr: 0,
        filesz: 0,
        memsz: 0,
        flags: 0,
        align: 0,
    };
}

#[derive(Clone, Copy)]
pub struct Image {
    pub entry: u64,
    pub segs: [Seg; 8],
    pub n: usize,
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

pub fn parse(bytes: &[u8]) -> Result<Image, &'static str> {
    if bytes.len() < 64 {
        return Err("ELF 头都不够 64 字节");
    }
    if !(bytes[0] == 0x7f && bytes[1] == b'E' && bytes[2] == b'L' && bytes[3] == b'F') {
        return Err("不是 ELF（magic 不对）");
    }
    if bytes[4] != 2 {
        return Err("不是 ELF64");
    }
    if bytes[5] != 1 {
        return Err("不是小端");
    }
    let e_type = rd16(bytes, 16);
    if e_type != 2 && e_type != 3 {
        return Err("不是可执行文件（e_type 既不是 EXEC 也不是 DYN）");
    }
    let machine = rd16(bytes, 18);
    if machine != EM_AARCH64 {
        return Err("不是 AArch64 的 ELF（e_machine != 183）");
    }

    let entry = rd64(bytes, 24);
    let phoff = rd64(bytes, 32) as usize;
    let phentsize = rd16(bytes, 54) as usize;
    let phnum = rd16(bytes, 56) as usize;

    if phnum == 0 {
        return Err("没有 program header");
    }
    if phentsize < 56 {
        return Err("program header 尺寸不对");
    }
    if phoff + phentsize * phnum > bytes.len() {
        return Err("program header 表越界（文件被截断？）");
    }

    let mut img = Image {
        entry,
        segs: [Seg::EMPTY; 8],
        n: 0,
    };

    for i in 0..phnum {
        let p = phoff + i * phentsize;
        let p_type = rd32(bytes, p);
        if p_type != PT_LOAD {
            continue;
        }
        if img.n >= img.segs.len() {
            return Err("PT_LOAD 段多于 8 个");
        }
        img.segs[img.n] = Seg {
            off: rd64(bytes, p + 8),
            vaddr: rd64(bytes, p + 16),
            filesz: rd64(bytes, p + 32),
            memsz: rd64(bytes, p + 40),
            flags: rd32(bytes, p + 4),
            align: rd64(bytes, p + 48),
        };
        img.n += 1;
    }

    if img.n == 0 {
        return Err("没有任何 PT_LOAD 段");
    }
    Ok(img)
}

/// 把段表打印成人能读的样子（`elf info` 与装载失败时都用它）
pub fn dump(img: &Image, bytes_len: usize) {
    crate::println!(
        "[ELF] entry={:#x}  PT_LOAD {} 段  文件 {} 字节",
        img.entry,
        img.n,
        bytes_len
    );
    for i in 0..img.n {
        let s = &img.segs[i];
        let f = if s.flags & PF_R != 0 { 'R' } else { '-' };
        let w = if s.flags & PF_W != 0 { 'W' } else { '-' };
        let x = if s.flags & PF_X != 0 { 'X' } else { '-' };
        crate::println!(
            "  [{}/{}] vaddr={:#x} off={:#x} filesz={:#x} memsz={:#x} {}{}{}",
            i + 1,
            img.n,
            s.vaddr,
            s.off,
            s.filesz,
            s.memsz,
            f,
            w,
            x
        );
    }
}

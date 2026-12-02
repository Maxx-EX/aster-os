// Aster Kernel — 格式清单（P5-6e）
//
// 这是"这台机器到底认得哪些格式"的唯一事实来源：终端 `formats`、设置页
// 第 11 页、docs/FORMATS.md 都从这里取数，改一处就全同步。
//
// 每条都写得克制：只写真的走通了路径的格式，能做到什么程度写在 note 里；
// 认不出来的一律不列，另有一张"不认"表在文档里明说。
#![allow(static_mut_refs)]

pub struct Fmt {
    /// 分组键（GRP 的 0..4）
    pub g: u8,
    /// 格式名
    pub name: &'static str,
    /// 魔数 / 识别依据（"无"表示按扩展名或位置认）
    pub magic: &'static str,
    /// 内核里的读法（命令或模块）
    pub cmd: &'static str,
    /// 支持到什么程度（诚实版）
    pub note: &'static str,
}

pub const GRP: [&str; 5] = ["磁盘与文件系统", "可执行与运行", "应用与包", "图形与文档", "文本与压缩"];

pub static FMT: [Fmt; 22] = [
    // ── 磁盘与文件系统 ────────────────────────────────────────────
    Fmt { g: 0, name: "ADSK 磁盘头", magic: "ADSK @ 扇区0", cmd: "info / df", note: "64 字节头 + 4 分区表，CRC32 自校验" },
    Fmt { g: 0, name: "AFS1 文件系统", magic: "AFS1 @ 块0", cmd: "ls / cat / wr / mkfs", note: "4 KiB 块，256 inode，目录 256 项" },
    Fmt { g: 0, name: "raw IMG 整盘镜像", magic: "扇区0 是 ADSK", cmd: "QEMU -drive / make img", note: "8 MiB，可直接 dd 到卡上" },
    Fmt { g: 0, name: "ISO9660 + Rock Ridge", magic: "CD001 @ 0x8001", cmd: "tools/mkiso.sh（主机侧）", note: "只做发行盘，内核不挂载 ISO" },
    // ── 可执行与运行 ─────────────────────────────────────────────
    Fmt { g: 1, name: "ELF64 AArch64 静态", magic: "7F 45 4C 46", cmd: "elf / run / s load", note: "ET_EXEC/ET_DYN，只吃 PT_LOAD" },
    Fmt { g: 1, name: "ELF64 动态（.so + PLT）", magic: "7F 45 4C 46 + .dynamic", cmd: "dl 演示 / 自研链接器", note: "R_AARCH64_RELATIVE / GLOB_DAT / JUMP_SLOT" },
    Fmt { g: 1, name: "XCE1 扁平可执行", magic: "XCE1", cmd: "xce <文件>", note: "28 字节头 + CRC32，入口限 0x44400000" },
    Fmt { g: 1, name: "DEX 字节码", magic: "dex\\n035", cmd: "dex <文件>", note: "自研最小解释器：类/方法/数组/画布" },
    Fmt { g: 1, name: "APK（zip 容器）", magic: "PK\\x03\\x04", cmd: "apk / apk2 <文件>", note: "只取 classes.dex + 资源子集，不是完整 Android" },
    // ── 应用与包 ─────────────────────────────────────────────────
    Fmt { g: 2, name: "ASPA 应用包 .asp", magic: "ASPA", cmd: "apps / launch <名>", note: "32 字节头 + ELF，标题最多 15 字节" },
    Fmt { g: 2, name: "AUP1 更新包 .aup", magic: "AUP1", cmd: "update check / apply", note: "绑 EX3 前 12 字节，只收本机包" },
    Fmt { g: 2, name: "星语源码 .xn", magic: "fn / let / print", cmd: "tools/xingc.py → .asp", note: "自研语言 Xing，编译成原生应用包" },
    Fmt { g: 2, name: "ASEPKG1 软件包 .ase", magic: "ASEPKG1\\0", cmd: "pkg install", note: "144 字节头+体，305 个索引条目" },
    // ── 图形与文档 ───────────────────────────────────────────────
    Fmt { g: 3, name: "BMP 位图", magic: "BM", cmd: "peek <文件>", note: "24/32bpp、BI_RGB、上下两种行序" },
    Fmt { g: 3, name: "PNG 位图", magic: "89 50 4E 47", cmd: "peek <文件>", note: "8bit RGB/RGBA、非隔行，zlib 解压" },
    Fmt { g: 3, name: "HTML（子集）", magic: "<!DOCTYPE / <html", cmd: "浏览器窗口", note: "标题/段落/列表/链接/代码，不做 CSS" },
    // ── 文本与压缩 ───────────────────────────────────────────────
    Fmt { g: 4, name: "UTF-8 纯文本", magic: "无（按内容）", cmd: "cat / wr / aedit", note: "按行切，中文双宽渲染" },
    Fmt { g: 4, name: "zlib / deflate 流", magic: "78 01 / 78 9C / 78 DA", cmd: "inflate（内部）", note: "PNG 的 IDAT、APK 的 zip 条目都走它" },
    Fmt { g: 4, name: "gzip .gz", magic: "1F 8B", cmd: "inflate（内部）", note: "剥 10 字节头后解 deflate" },
    Fmt { g: 4, name: "tar（ustar）", magic: "ustar @ 257", cmd: "主机侧 mkdist", note: "只在做发行包时用，内核不读" },
    Fmt { g: 4, name: "AFP 刷写流", magic: "AFP1（串口帧）", cmd: "tools/afp-flash.py", note: "底层模式下整盘写，带应答" },
    Fmt { g: 4, name: "EX3 设备指纹", magic: "12 字节 tag", cmd: "ex3 / info", note: "构建期生成，AUP 与签名都绑它" },
];


/// P5-6f：把格式表导出成 AFS 里的 /formats.txt，应用窗终端 aterm 敲 `formats` 就能看
/// 幂等：文件已存在就跳过（不覆盖用户改过的版本）
pub fn export_afs() -> Result<usize, &'static str> {
    if !crate::blk::available() {
        return Err("没有 virtio-blk");
    }
    if crate::vfs::open("/formats.txt", false).is_ok() {
        return Ok(0);
    }
    let fd = match crate::vfs::open("/formats.txt", true) {
        Ok(fd) => fd,
        Err(_) => return Err("建 /formats.txt 失败"),
    };
    let mut w = W { fd, n: 0, total: 0 };
    w.push("Aster 支持格式 21 种 / 5 组（formats <词> 过滤）\n");
    for (gi, g) in GRP.iter().enumerate() {
        w.push("\n[");
        w.push(g);
        w.push("]\n");
        for k in 0..gcount(gi as u8) {
            if let Some(i) = gnth(gi as u8, k) {
                let f = &FMT[i];
                w.push("  ");
                w.push(f.name);
                w.push(" | ");
                w.push(f.magic);
                w.push(" | ");
                w.push(f.cmd);
                w.push("\n");
            }
        }
    }
    w.push("\n不认：JPEG/GIF/WebP/WAV/MP3/MP4/PDF/DOCX/PE/Mach-O/WASM\n");
    w.flush();
    let n = w.total;
    crate::vfs::close(fd);
    Ok(n)
}

/// 一段一段往 fd 里倒字节，避免一次写几千字节把块缓存压满
pub struct W {
    pub fd: i32,
    pub n: usize,
    pub total: usize,
}

static mut WBUF: [u8; 480] = [0; 480];

impl W {
    pub fn new(fd: i32) -> W {
        W { fd, n: 0, total: 0 }
    }
    pub fn push(&mut self, s: &str) {
        for b in s.bytes() {
            if self.n >= 472 {
                self.flush();
            }
            unsafe {
                WBUF[self.n] = b;
            }
            self.n += 1;
        }
    }
    pub fn flush(&mut self) {
        if self.n > 0 {
            let n = self.n;
            let r = unsafe { crate::vfs::write(self.fd, &WBUF[..n]) };
            if r > 0 {
                self.total += n as usize;
            }
            self.n = 0;
        }
    }
}

/// 分组内条目数
pub fn gcount(g: u8) -> usize {
    FMT.iter().filter(|f| f.g == g).count()
}

/// 按组取第 k 条（k 是该组内序号）
pub fn gnth(g: u8, k: usize) -> Option<usize> {
    let mut n = 0;
    for (i, f) in FMT.iter().enumerate() {
        if f.g == g {
            if n == k {
                return Some(i);
            }
            n += 1;
        }
    }
    None
}

/// 关键字命中（名称/魔数/命令/说明）
pub fn hits(kw: &str) -> usize {
    if kw.is_empty() {
        return FMT.len();
    }
    FMT.iter().filter(|f| f.name.contains(kw) || f.cmd.contains(kw) || f.magic.contains(kw) || f.note.contains(kw)).count()
}

pub fn nth_hit(kw: &str, k: usize) -> Option<usize> {
    let mut n = 0;
    for (i, f) in FMT.iter().enumerate() {
        if kw.is_empty() || f.name.contains(kw) || f.cmd.contains(kw) || f.magic.contains(kw) || f.note.contains(kw) {
            if n == k {
                return Some(i);
            }
            n += 1;
        }
    }
    None
}

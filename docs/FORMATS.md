# Aster 支持的格式清单

这份表是"这台机器到底认得什么"的完整口径，和内核里的 `kernel/src/formats.rs` 一一对应。
终端敲 `formats` 就能看到同一份；设置 → 第 11 页「格式」是它的图形版。

一共 **21 种**，分 **5 组**。只列真的走通过路径的，能做到什么程度写在最后一列。

## 磁盘与文件系统

| 格式 | 识别依据 | 怎么读 | 支持程度 |
|---|---|---|---|
| ADSK 磁盘头 | 扇区 0 的 `ADSK` | `info` / `disk` / `df` | 64 字节头 + 4 条分区表，CRC32 自校验 |
| AFS1 文件系统 | 块 0 的 `AFS1` | `ls` / `cat` / `wr` / `mkfs` | 4 KiB 块、256 inode、目录 256 项、块缓存 |
| raw IMG 整盘镜像 | 扇区 0 是 ADSK 头 | QEMU `-drive` / `make img` | 8 MiB，可直接 `dd` 到 SD 卡 |
| ISO9660 + Rock Ridge | `CD001` @ 0x8001 | `tools/mkiso.sh`（主机侧） | 只做发行盘，内核不挂 ISO |

## 可执行与运行

| 格式 | 识别依据 | 怎么读 | 支持程度 |
|---|---|---|---|
| ELF64 AArch64 静态 | `7F 45 4C 46` | `elf` / `run` / `s load` | 只认 ET_EXEC/ET_DYN 的 PT_LOAD，其余段忽略 |
| ELF64 动态（.so + PLT） | ELF + `.dynamic` | `dl` 演示 / 自研链接器 | `R_AARCH64_RELATIVE` / `GLOB_DAT` / `JUMP_SLOT` |
| XCE1 扁平可执行 | `XCE1` | `xce <文件>` | 28 字节头 + CRC32，入口必须落在 0x44400000 |
| DEX 字节码 | `dex\n035` | `dex <文件>` | 自研最小解释器：类/方法/数组/int 运算/画布 |
| APK（zip 容器） | `PK\x03\x04` | `apk` / `apk2` | 只取 classes.dex 与资源子集，不是完整 Android |

## 应用与包

| 格式 | 识别依据 | 怎么读 | 支持程度 |
|---|---|---|---|
| ASPA 应用包 `.asp` | `ASPA` | `apps` / `launch <名>` | 32 字节头 + ELF 原样，标题 ≤ 15 字节 |
| AUP1 更新包 `.aup` | `AUP1` | `update check` / `apply` | 绑本机 EX3 前 12 字节，只收本机的包 |
| ASEPKG1 软件包 `.ase` | `ASEPKG1\0` | `pkg install` / `pkg run` | 96 字节头+体，315 个索引条目（5 个包体是真 ELF），带依赖装 |

## 图形与文档

| 格式 | 识别依据 | 怎么读 | 支持程度 |
|---|---|---|---|
| BMP 位图 | `BM` | `peek <文件>` | 24/32bpp、BI_RGB 无压缩，上下两种行序 |
| PNG 位图 | `89 50 4E 47` | `peek <文件>` | 8bit RGB/RGBA、非隔行，自己写的 zlib inflate |
| HTML（子集） | `<!DOCTYPE` / `<html` | 浏览器窗口 `web` | 标题/段落/列表/链接/代码，折叠空白按窗宽折行，不做 CSS |

## 文本与压缩

| 格式 | 识别依据 | 怎么读 | 支持程度 |
|---|---|---|---|
| UTF-8 纯文本 | 无（按内容） | `cat` / `wr` / `aedit` | 按行切；中文双宽渲染；编辑器可组合多字节输入 |
| zlib / deflate 流 | `78 01` / `78 9C` / `78 DA` | inflate（内部） | PNG 的 IDAT、APK 的 zip 条目都走它 |
| gzip `.gz` | `1F 8B` | inflate（内部） | 剥 10 字节头后解 deflate |
| tar（ustar） | 257 偏移的 `ustar` | 主机侧 `mkdist.sh` | 只在做发行包时用，内核不读 |
| AFP 刷写流 | 串口 `AFP1` 帧 | `tools/afp-flash.py` | 底层模式整盘写，带分块应答 |
| EX3 设备指纹 | 12 字节 tag | `ex3` / `info` | 构建期生成，AUP 与签名都绑它 |

## 明确不认的

下面这些**没有**实现，别指望能打开：

- 图片：JPEG、GIF、WebP、TIFF、AVIF、HEIF、RAW
- 音视频：WAV、FLAC、MP3、OGG、MP4、MKV
- 压缩/归档：ZIP（除 APK 那条）、7z、rar
- 文档：PDF、DOCX/XLSX/PPTX
- 文件系统：ext4、NTFS、FAT32、ISO 挂载（ISO 只生成不挂载）
- 可执行：PE/COFF、Mach-O、Java `.class`、WASM

这几类要么是"要一个完整的解码器"，要么属于路线图后面的阶段（阶段八 PE 兼容、
阶段六 TLS、阶段九真机），现在一律不假装支持。

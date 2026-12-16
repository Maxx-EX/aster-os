# Aster OS v1.0.8 多平台发行说明

本版把“星语工具链”和“Aster OS 系统镜像”分开交付：

## v1.0.8 更新与优化

- **浏览器表格**：`html.rs` 新增表格缓冲与列宽计算，`<table>/<tr>/<th>/<td>` 变成 kind 10/11 的行；表头压细线，宽表自动削列，列宽与位图字体的 8px/16px 网格对齐。
- **无屏核对**：新增 `web text`，把解析后的行按 `[kind] 内容` 打到串口；`web` 同时报告表格数量、行数与最大列数。
- **测试**：`make test` 51 项全绿，新增“表格进解析器（1 表 6 行 3 列）”与“6 行分隔符同列”两条结构断言。
- 其他能力与 v1.0.7 相同（版本单一来源、内核 LTO、可复现打包、Termux `--check` 体检）。

## v1.0.7 更新与优化

- **版本单一来源**：仓库根 `VERSION` 文件是唯一可改处，`kernel/build.rs` 读取后编进内核，`fb/settings/update/shell` 不再各写一份 1.0.x 字面量；`mkrelease/mksdk/mktermuxdeb/mkdist/mkiso` 默认也读它。
- **内核 LTO**：`kernel/Cargo.toml` 打开 `lto = true`，跨 crate 内联；用 `aarch64-none-elf` 工具链实测内核 `.ast` 由 1,344,784 字节降到 1,340,688 字节。
- **可复现发行包**：`tar --sort=name --mtime='UTC 2020-01-01' --owner=0 --group=0 --numeric-owner` + `gzip -9n`，ZIP 用 `-9 -X`；同样的源码可得到逐字节一致的包，体积也比默认压缩更小。
- **Termux 安装器自检**：新增 `sh termux-install.sh --check`，只读报告 pkg/apt/dpkg、python、curl、unzip、QEMU full/headless、可选 clang/binutils/python-tk、`dpkg --audit` 损坏状态与本地 deb 是否存在；失败时列出具体失败项，不再只说一句 "failed"。

| 平台 | 推荐资产 | 形态 | 说明 |
|---|---|---|---|
| Linux / macOS | `aster-os-1.0.8.iso`、`aster-os-1.0.8-virt.img`、`aster-1.0.8-linux.tar.gz`、`aster-xing-1.0.8-linux.tar.gz` | ISO / RAW / TAR.GZ | ISO 与 virt 镜像用于 QEMU/PC 启动；Linux 包内含 QEMU 启动器和星语工具链。 |
| 树莓派 3B/3B+/4B | `aster-os-1.0.8-sdcard.img.xz` | 可刷写 SD 卡镜像 | 双分区 MBR + FAT32 boot + AsterFS；QEMU `raspi3b` 已验证 SDHCI/MBR/AsterFS 数据路径，真机 SDIO/BCM43438/WPA2 仍需上机确认。 |
| Termux | `aster-1.0.8-termux.zip`、`aster-xing-1.0.8-termux.zip`、`aster-xing_1.0.8_aarch64.deb`、`aster-os-termux_1.0.8_aarch64.deb`、`aster-termux-installer-1.0.8.sh` | ZIP / DEB / SH | 内含 Termux QEMU 启动脚本、VNC 说明、星语解释器/编译器/编写器源码、pkg 安装器和 Termux 前缀 deb。 |
| Windows | `aster-os-1.0.8-windows-xing.zip`、`aster-xing-1.0.8-windows.zip` | ZIP | 星语跨平台解释器、编写器、XUI 编译器和 `.bat` 启动器；Aster OS 内核不是 Windows 原生内核，系统运行需另装 QEMU 并使用 ISO/IMG。 |
| 全平台源码/工具链 | `aster-xing-1.0.8.tar.gz`、`aster-os-1.0.8-src.tar.gz`、`aster-sdk-1.0.8-toolchains.tar.gz` | TAR.GZ | 含 Python 跨平台工具、AArch64 交叉编译脚本、AsterLibc、示例和 Markdown 文档。 |

## 星语三件套

1. **专用编译器**：`xingc.py` / `xing compile`，把 `.xn` 编译成 Aster 原生 `.asp`（AArch64 ELF + ASPA 头）。
2. **专用解释器**：`xingrun.py` / `xing run`，在 Windows、Linux、macOS、Termux 上直接执行 `.xn`，不需要交叉工具链。
3. **专用编写器**：`xing_editor.py` / `xing edit`，Tkinter 图形编辑器，支持高亮、打开保存、解释运行、语法检查和编译。

## 快速开始

### Linux / macOS

```sh
tar xzf aster-xing-1.0.8-linux.tar.gz
cd aster-xing-1.0.8
./xing run examples/hello.xn
./xing check examples/syntax.xn
./xing edit examples/hello.xn
```

编译 Aster 应用需要 AArch64 交叉工具链和 `sysroot/`：

```sh
./xing compile examples/hello.xn -o build/hello.asp --title hello
```

### Windows

解压 `aster-xing-1.0.8-windows.zip` 后：

```bat
xing.bat run examples\hello.xn
xing.bat check examples\syntax.xn
xing-editor.bat examples\hello.xn
```

若提示找不到 Python，请安装 Python 3.9+，安装时勾选 **Add Python to PATH**。

### Termux

推荐使用专用安装器：

```sh
pkg update
pkg install -y python curl unzip
curl -fL -o termux-install.sh https://github.com/Maxx-EX/aster-os/releases/download/v1.0.8/aster-termux-installer-1.0.8.sh
sh termux-install.sh all
```

也可以安装 Termux deb：

```sh
pkg install -y python unzip
command -v qemu-system-aarch64 || command -v qemu-system-aarch64-headless || pkg install -y qemu-system-aarch64-headless
pkg install ./aster-xing_1.0.8_aarch64.deb
pkg install ./aster-os-termux_1.0.8_aarch64.deb
```

OS deb 使用 `qemu-system-aarch64-headless | qemu-system-aarch64` 替代依赖，已安装任一 QEMU 变体时不会强制安装互斥版本。若 `pkg` 不接受本地 deb 路径，改用 `apt install ./<包名>.deb`；不要使用 `dpkg -i --force-depends` 强装旧包。若 `pkg install python clang binutils` 因 Python 版本冲突失败，先执行 `pkg update && pkg upgrade -y` 和 `apt --fix-broken install -y`，再重跑安装器；`clang/binutils/python-tk` 为可选依赖，失败不阻塞 CLI。手动 ZIP 方式：

```sh
unzip aster-xing-1.0.8-termux.zip
cd aster-xing-1.0.8
sh termux-xing.sh run examples/hello.xn
```

安装后可使用 `aster` 或 `aster-os` 启动 QEMU/VNC，使用 `xing run/check/compile/lexicon` 操作星语。图形编辑器需要 `python-tk`；无 Tk 环境时使用命令行。

## ISO 与 IMG 的边界

- `aster-os-1.0.8.iso`：Aster OS 启动载荷/工具发行 ISO，主要用于 QEMU 或支持该启动链的 PC 环境。
- `aster-os-1.0.8-virt.img`：QEMU `virt` 机器使用的 AsterFS 数据盘。
- `aster-os-1.0.8-sdcard.img.xz`：树莓派 SD 卡镜像，使用 `tools/flash_pi.py` 或 `dd`/Raspberry Pi Imager 写入。
- Windows 不提供“原生 Aster 内核 ISO”；Windows 资产是星语主机工具链和 QEMU 运行资料。

## 文档

- `docs/XING.md`：星语语法、编译器、解释器和工作台说明。
- `docs/XUI.md`：星芒 UI 布局语言。
- `docs/XING-LEXICON.md`：766 个词法符号目录。
- `docs/SDK.md`：完整 SDK 布局与构建方式。
- `docs/PHONE_UI_REQUIREMENTS.md`：Aster Phone 手机 UI 布局、玻璃、设置页与动效要求。
- `docs/ECOSYSTEM_REQUIREMENTS.md`：星语/XUI、包格式、商店、文件、通知、安全、Termux 与发布生态要求。
- `termux-run/TERMUX.md`：Termux + QEMU + VNC 运行说明。

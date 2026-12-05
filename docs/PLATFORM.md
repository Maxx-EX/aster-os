# Aster OS v1.0.6 多平台发行说明

本版把“星语工具链”和“Aster OS 系统镜像”分开交付：

| 平台 | 推荐资产 | 形态 | 说明 |
|---|---|---|---|
| Linux / macOS | `aster-os-1.0.6.iso`、`aster-os-1.0.6-virt.img`、`aster-1.0.6-linux.tar.gz`、`aster-xing-1.0.6-linux.tar.gz` | ISO / RAW / TAR.GZ | ISO 与 virt 镜像用于 QEMU/PC 启动；Linux 包内含 QEMU 启动器和星语工具链。 |
| 树莓派 3B/3B+/4B | `aster-os-1.0.6-sdcard.img.xz` | 可刷写 SD 卡镜像 | 双分区 MBR + FAT32 boot + AsterFS；QEMU `raspi3b` 已验证 SDHCI/MBR/AsterFS 数据路径，真机 SDIO/BCM43438/WPA2 仍需上机确认。 |
| Termux | `aster-1.0.6-termux.zip`、`aster-xing-1.0.6-termux.zip` | ZIP | 内含 Termux QEMU 启动脚本、VNC 说明、星语解释器/编译器/编写器源码。 |
| Windows | `aster-os-1.0.6-windows-xing.zip`、`aster-xing-1.0.6-windows.zip` | ZIP | 星语跨平台解释器、编写器、XUI 编译器和 `.bat` 启动器；Aster OS 内核不是 Windows 原生内核，系统运行需另装 QEMU 并使用 ISO/IMG。 |
| 全平台源码/工具链 | `aster-xing-1.0.6.tar.gz`、`aster-os-1.0.6-src.tar.gz`、`aster-sdk-1.0.6-toolchains.tar.gz` | TAR.GZ | 含 Python 跨平台工具、AArch64 交叉编译脚本、AsterLibc、示例和 Markdown 文档。 |

## 星语三件套

1. **专用编译器**：`xingc.py` / `xing compile`，把 `.xn` 编译成 Aster 原生 `.asp`（AArch64 ELF + ASPA 头）。
2. **专用解释器**：`xingrun.py` / `xing run`，在 Windows、Linux、macOS、Termux 上直接执行 `.xn`，不需要交叉工具链。
3. **专用编写器**：`xing_editor.py` / `xing edit`，Tkinter 图形编辑器，支持高亮、打开保存、解释运行、语法检查和编译。

## 快速开始

### Linux / macOS

```sh
tar xzf aster-xing-1.0.6-linux.tar.gz
cd aster-xing-1.0.6
./xing run examples/hello.xn
./xing check examples/syntax.xn
./xing edit examples/hello.xn
```

编译 Aster 应用需要 AArch64 交叉工具链和 `sysroot/`：

```sh
./xing compile examples/hello.xn -o build/hello.asp --title hello
```

### Windows

解压 `aster-xing-1.0.6-windows.zip` 后：

```bat
xing.bat run examples\hello.xn
xing.bat check examples\syntax.xn
xing-editor.bat examples\hello.xn
```

若提示找不到 Python，请安装 Python 3.9+，安装时勾选 **Add Python to PATH**。

### Termux

```sh
unzip aster-xing-1.0.6-termux.zip
cd aster-xing-1.0.6
sh termux-xing.sh run examples/hello.xn
```

Termux 图形编辑器需要 `python-tk`；无 Tk 环境时可使用 `xing run/check/compile/lexicon` 命令行。

## ISO 与 IMG 的边界

- `aster-os-1.0.6.iso`：Aster OS 启动载荷/工具发行 ISO，主要用于 QEMU 或支持该启动链的 PC 环境。
- `aster-os-1.0.6-virt.img`：QEMU `virt` 机器使用的 AsterFS 数据盘。
- `aster-os-1.0.6-sdcard.img.xz`：树莓派 SD 卡镜像，使用 `tools/flash_pi.py` 或 `dd`/Raspberry Pi Imager 写入。
- Windows 不提供“原生 Aster 内核 ISO”；Windows 资产是星语主机工具链和 QEMU 运行资料。

## 文档

- `docs/XING.md`：星语语法、编译器、解释器和工作台说明。
- `docs/XUI.md`：星芒 UI 布局语言。
- `docs/XING-LEXICON.md`：766 个词法符号目录。
- `docs/SDK.md`：完整 SDK 布局与构建方式。
- `termux-run/TERMUX.md`：Termux + QEMU + VNC 运行说明。

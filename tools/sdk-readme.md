# Aster OS 1.0.6 完整 SDK

这个包把 Aster 应用开发需要的材料放在一起：

- `aster-pkg/`：包格式规范、`pkgtool.py`、C/C++/Rust/汇编/星语统一构建入口、SDK 头文件和模板。
- `aster-libc/`：AsterLibc 头文件、源码、静态库 `libasterlibc.a`、链接脚本和示例。
- `xing/`：星语编译器 `xingc.py`、`.xn` 示例、XUI 编译器、CRT/静态库 sysroot 和文档。
- `docs/`：应用 SDK、星语、XUI、包格式、补丁和 TLS 文档。
- `tools/`：QEMU 启动脚本、树莓派刷写脚本、环境体检和星语安装脚本。
- `examples/`：星语与 XUI 示例源码。

## 主机依赖

```bash
sudo apt install build-essential gcc-aarch64-linux-gnu g++-aarch64-linux-gnu \
  binutils-aarch64-linux-gnu python3 python3-pil make xz-utils zip unzip
rustup target add aarch64-unknown-none   # 仅 Rust 模板需要
```

如果使用项目已验证的 xPack 工具链，可设置：

```bash
export CROSS=aarch64-none-elf-
```

## 快速开始：C 应用

```bash
cd aster-pkg/toolchains
ASTER=/path/to/aster-os SDK=../sdk/include ./build.sh c templates/c/main.c demo_c
# 产物：build/demo_c.elf 与 build/demo_c.asp
```

`ASTER` 指向包含 `build/libc/start.o`、`build/libc/libasterlibc.a` 和 `libc/aster_user.ld` 的 Aster OS 仓库。

## 快速开始：星语

```bash
cd xing
python3 xingc.py examples/hello.xn -o hello.asp --title hello
```

也可以走统一入口：

```bash
cd aster-pkg/toolchains
ASTER=/path/to/aster-os SDK=../sdk/include ./build.sh xn ../../xing/examples/hello.xn demo_xn
```

把 `.asp` 放进 AsterFS 后，在系统 shell 中执行：

```text
launch hello
```

## Termux / 手机端

1. 在 Termux 安装 QEMU：`pkg install qemu-system-aarch64-headless`；若已安装 `qemu-system-aarch64` 完整版或 headless 版，则无需重复安装，启动脚本会自动识别。
2. 解压 `aster-1.0.6-termux.zip`。
3. 进入 `aster-elf/`，执行 `sh termux-run.sh`；安装 deb/安装器后也可直接执行 `aster` 或 `aster-os`。
4. 用 VNC Viewer 连接 `127.0.0.1:5901`，点击桌面第五格「星语」打开星语工作台。

Termux 包内附带 `xing/` 目录、`.xn` 示例、预编译 `.asp` 和 `TERMUX.md`。手机端 QEMU 主要用于运行 Aster OS；在 Termux 主机上编译星语仍建议使用 Linux 主机或 proot Ubuntu，并安装 ARM64 交叉编译器。

## 许可

Aster OS、AsterLibc、星语编译器与 aster-pkg 工具均按 MIT 许可证发布。

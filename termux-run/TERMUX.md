# Aster OS 1.0.7 · Termux 专用版与 pkg 安装说明

## 先体检再安装（v1.0.7）

```sh
sh termux-install.sh --check
```

只读报告，不改任何文件：pkg/apt/dpkg 是否可用、python/curl/unzip 是否就绪、QEMU full 或 headless 是否已装、可选 clang/binutils/python-tk 状态、`dpkg --audit` 是否有损坏包、本地 deb 是否齐全。必需项有缺失时会给出对应修复命令，补齐后再执行 `sh termux-install.sh all`。

## 1. 最快安装：Termux 专用安装器

在 Termux 中执行：

```sh
pkg update
pkg install -y python curl unzip
curl -fL -o termux-install.sh https://github.com/Maxx-EX/aster-os/releases/download/v1.0.7/aster-termux-installer-1.0.7.sh
sh termux-install.sh all
```

安装器会：

1. 必需依赖只包括 Python、unzip 和 QEMU；若已安装 `qemu-system-aarch64` 或 `qemu-system-aarch64-headless`，安装器会跳过 QEMU，避免 full/headless 互斥冲突；
2. `clang`、`binutils`、`python-tk` 是可选编译/图形依赖，安装失败不会阻塞星语 CLI 和 Aster OS 运行文件；
3. 下载 `aster-1.0.7-termux.zip` 与 `aster-xing-1.0.7-termux.zip`；
4. 安装到 `/data/data/com.termux/files/usr/opt/aster-os` 和 `/data/data/com.termux/files/usr/opt/aster-xing`；
5. 在 `$PREFIX/bin` 建立 `aster`、`aster-os`、`xing`、`aster-xing` 命令。

只安装星语工具链：

```sh
sh termux-install.sh xing
```

只安装 Aster OS QEMU 运行包：

```sh
sh termux-install.sh os
```

跳过 `pkg` 自动安装依赖（适合已经装好依赖的环境）：

```sh
ASTER_SKIP_PKG=1 sh termux-install.sh all
```

## 2. 使用 Termux pkg / deb 包

v1.0.7 额外提供按 Termux 前缀打包的 `.deb`：

- `aster-xing_1.0.7_aarch64.deb`：星语编译器、解释器、统一 CLI、Tkinter 编写器、XUI、sysroot、示例和文档。
- `aster-os-termux_1.0.7_aarch64.deb`：Aster OS ARM64 启动载荷、AsterFS 数据镜像、Termux QEMU 启动脚本、VNC 说明、星语源码和预编译 `.asp`。

先安装 Python/unzip；QEMU 只在缺失时安装，已有完整版或无头版都不要重复安装：

```sh
pkg update
pkg install -y python unzip
command -v qemu-system-aarch64 || command -v qemu-system-aarch64-headless || pkg install -y qemu-system-aarch64-headless
```

然后用 `pkg` 或 `apt` 安装本地 deb，让包管理器解析依赖；不要使用 `dpkg -i --force-depends`，否则可能留下依赖未配置的损坏包：

```sh
pkg install ./aster-xing_1.0.7_aarch64.deb
pkg install ./aster-os-termux_1.0.7_aarch64.deb
```

如果当前 Termux 的 `pkg` 包装器不接受本地路径，可直接使用 apt：

```sh
apt install ./aster-xing_1.0.7_aarch64.deb
apt install ./aster-os-termux_1.0.7_aarch64.deb
```

新版 OS deb 的依赖声明为 `qemu-system-aarch64-headless | qemu-system-aarch64`，apt 会接受已安装的任一 QEMU 变体。若手机上的旧 deb 仍只声明 `qemu-system-aarch64-headless`，请重新下载本轮新版 deb，不要用 `--force-depends` 强行安装。

如果 `pkg install python clang binutils` 因 `python-ensurepip-wheel` 或 `python` 版本冲突失败，先修复 Termux 包数据库，再重试安装器：

```sh
pkg update
pkg upgrade -y
apt --fix-broken install -y
sh termux-install.sh all
```

安装后执行：

```sh
aster
# 或使用完整命令名
aster-os
xing run examples/hello.xn
xing check examples/syntax.xn
xing lexicon
```

图形编写器需要 Termux 的 Tk 支持；若 `xing edit` 提示缺少 Tkinter，请安装 `python-tk` 或使用命令行子命令。

> 说明：deb 按 `/data/data/com.termux/files/usr` 前缀和 `aarch64` 架构生成，云主机构建环境已完成 `dpkg-deb` 结构与内容校验；真机 Termux 的 `pkg/apt` 依赖解析和弹窗 GUI 仍需在手机上验收。

## 3. 手动使用 ZIP 包

解压 `aster-1.0.7-termux.zip` 后进入目录：

```sh
unzip aster-1.0.7-termux.zip
cd aster-elf
sh termux-run.sh
```

脚本会启动 QEMU 并开放 VNC：

- 地址：`127.0.0.1:5901`
- 手机端安装 VNC Viewer，连接 `127.0.0.1:5901`
- 串口日志写入 `/sdcard/aster.log`

进入桌面后，点击底部 dock 或左侧栏的「星语」即可打开星语工作台；也可以在终端执行：

```text
launch xide
```

星语专用 ZIP 包可单独解压：

```sh
unzip aster-xing-1.0.7-termux.zip
cd aster-xing-1.0.7
sh termux-xing.sh run examples/hello.xn
```

## 4. 星语示例

包内 `xing/` 目录包含：

- `xingc.py`：星语编译器。
- `xingrun.py`：跨平台树遍历解释器。
- `xing.py`：统一 CLI 入口。
- `xing_editor.py`：Tkinter 图形编写器。
- `examples/`：`hello.xn`、`arrays.xn`、`syntax.xn` 等源码。
- `xhello.asp`、`xide.asp`：预编译应用包。
- `sysroot/`：`start.o`、`libasterlibc.a`、`aster_user.ld`。
- `xui/`：XUI 声明式界面编译器与示例。
- `XING.md`、`XUI.md`、`XING-LEXICON.md`：语言、界面和 766 个词法符号说明。

在 Aster OS 内可直接运行镜像自带的星语应用：

```text
launch xide
launch xhello
```

如果要在 Termux 主机上重新编译 `.xn`，需要 Python 3 和 ARM64 交叉编译器：

```sh
pkg install python clang binutils
# 若 Termux 仓库提供 aarch64-linux-gnu-gcc，也可直接安装；
# 否则建议在 proot Ubuntu 中安装 gcc-aarch64-linux-gnu。
python3 xing/xingc.py xing/examples/hello.xn -o xhello.asp --title hello
```

注意：Android/Termux 主机上的 QEMU 主要用于运行 Aster OS；完整交叉编译环境建议使用 Linux 主机或 proot Ubuntu。

## 5. 常见问题

- **画面黑屏**：确认 VNC Viewer 连接的是 `127.0.0.1:5901`，并等待 QEMU 完成引导。
- **手机卡顿**：Android 上通常只能使用 TCG 软件模拟；可关闭其他后台应用，或在 ARM64 Linux 主机使用 KVM。
- **没有键盘**：VNC Viewer 可唤起软键盘；桌面终端也支持 virtio-keyboard 输入。
- **退出 QEMU**：在 Aster OS 终端执行 `poweroff`，或直接关闭 QEMU/VNC 会话。
- **`pkg install ./xxx.deb` 失败**：改用 `apt install ./xxx.deb`；本地 deb 不会自动从 GitHub 下载依赖，需先执行 `pkg update` 并安装依赖。
- **`aster: command not found`**：新版安装器和 deb 会创建 `aster` 与 `aster-os`；旧版只提供 `aster-os` 时先执行 `aster-os`，或重新安装本轮新版 deb/安装器。
- **QEMU full/headless 冲突**：先执行 `command -v qemu-system-aarch64` 和 `command -v qemu-system-aarch64-headless`；任一命令存在就不要重复安装另一个变体。新版 OS deb 已使用替代依赖，安装器也会自动跳过已存在的 QEMU；旧 deb 请替换为新版，不要用 `dpkg -i --force-depends` 强装。
- **Python 依赖版本冲突**：执行 `pkg update && pkg upgrade -y`，再执行 `apt --fix-broken install -y`，然后重跑安装器；`clang/binutils/python-tk` 失败不会阻塞星语 CLI。
- **SD 卡/真机**：Termux 包是 QEMU 运行包；树莓派真机刷写请使用 `aster-os-1.0.7-sdcard.img.xz` 和 `tools/flash_pi.py`。

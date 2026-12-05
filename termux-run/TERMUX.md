# Aster OS 1.0.6 · Termux 专用版与 pkg 安装说明

## 1. 最快安装：Termux 专用安装器

在 Termux 中执行：

```sh
pkg update
pkg install -y python curl unzip
curl -fL -o termux-install.sh https://github.com/Maxx-EX/aster-os/releases/download/v1.0.6/aster-termux-installer-1.0.6.sh
sh termux-install.sh all
```

安装器会：

1. 使用 `pkg` 安装 Python、clang、binutils、unzip 和 QEMU 依赖；若已安装 `qemu-system-aarch64` 或 `qemu-system-aarch64-headless`，安装器会跳过 QEMU，避免 full/headless 互斥冲突；
2. 下载 `aster-1.0.6-termux.zip` 与 `aster-xing-1.0.6-termux.zip`；
3. 安装到 `/data/data/com.termux/files/usr/opt/aster-os` 和 `/data/data/com.termux/files/usr/opt/aster-xing`；
4. 在 `$PREFIX/bin` 建立 `aster-os`、`xing`、`aster-xing` 命令。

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

v1.0.6 额外提供按 Termux 前缀打包的 `.deb`：

- `aster-xing_1.0.6_aarch64.deb`：星语编译器、解释器、统一 CLI、Tkinter 编写器、XUI、sysroot、示例和文档。
- `aster-os-termux_1.0.6_aarch64.deb`：Aster OS ARM64 启动载荷、AsterFS 数据镜像、Termux QEMU 启动脚本、VNC 说明、星语源码和预编译 `.asp`。

先安装 Python/unzip；QEMU 只在缺失时安装，已有完整版或无头版都不要重复安装：

```sh
pkg update
pkg install -y python unzip
command -v qemu-system-aarch64 || command -v qemu-system-aarch64-headless || pkg install -y qemu-system-aarch64-headless
```

然后安装本地 deb：

```sh
pkg install ./aster-xing_1.0.6_aarch64.deb
pkg install ./aster-os-termux_1.0.6_aarch64.deb
```

新版 OS deb 的依赖声明为 `qemu-system-aarch64-headless | qemu-system-aarch64`，apt 会接受已安装的任一 QEMU 变体。如果当前 Termux 的 `pkg` 包装器不接受本地路径，可直接使用 apt：

```sh
apt install ./aster-xing_1.0.6_aarch64.deb
apt install ./aster-os-termux_1.0.6_aarch64.deb
```

若旧版 deb 仍因 full/headless 互斥而拒绝安装，但 `command -v qemu-system-aarch64` 或 `command -v qemu-system-aarch64-headless` 已能找到 QEMU，可在确认 `python`、`unzip` 已安装后直接用 dpkg 安装：

```sh
dpkg -i ./aster-os-termux_1.0.6_aarch64.deb
```

安装后执行：

```sh
aster-os
xing run examples/hello.xn
xing check examples/syntax.xn
xing lexicon
```

图形编写器需要 Termux 的 Tk 支持；若 `xing edit` 提示缺少 Tkinter，请安装 `python-tk` 或使用命令行子命令。

> 说明：deb 按 `/data/data/com.termux/files/usr` 前缀和 `aarch64` 架构生成，云主机构建环境已完成 `dpkg-deb` 结构与内容校验；真机 Termux 的 `pkg/apt` 依赖解析和弹窗 GUI 仍需在手机上验收。

## 3. 手动使用 ZIP 包

解压 `aster-1.0.6-termux.zip` 后进入目录：

```sh
unzip aster-1.0.6-termux.zip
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
unzip aster-xing-1.0.6-termux.zip
cd aster-xing-1.0.6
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
- **QEMU full/headless 冲突**：先执行 `command -v qemu-system-aarch64` 和 `command -v qemu-system-aarch64-headless`；任一命令存在就不要重复安装另一个变体。新版 OS deb 已使用替代依赖，安装器也会自动跳过已存在的 QEMU；旧 deb 可在依赖齐全后用 `dpkg -i ./aster-os-termux_1.0.6_aarch64.deb` 直接安装。
- **SD 卡/真机**：Termux 包是 QEMU 运行包；树莓派真机刷写请使用 `aster-os-1.0.6-sdcard.img.xz` 和 `tools/flash_pi.py`。

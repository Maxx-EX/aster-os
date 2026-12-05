# Aster OS 1.0.6 · Termux 与星语使用说明

## 1. 安装 QEMU

在 Termux 中执行：

```sh
pkg update
pkg install qemu-system-aarch64-headless
```

如果 Termux 源里没有 QEMU，可安装 `proot-distro`，在 Ubuntu 里执行：

```sh
pkg install proot-distro
proot-distro install ubuntu
proot-distro login ubuntu
apt update
apt install -y qemu-system-arm
```

## 2. 启动 Aster OS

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

## 3. 星语示例

包内 `xing/` 目录包含：

- `xingc.py`：星语编译器。
- `examples/`：`hello.xn`、`arrays.xn`、`syntax.xn` 等源码。
- `xhello.asp`、`xide.asp`：预编译应用包。
- `sysroot/`：`start.o`、`libasterlibc.a`、`aster_user.ld`。
- `xui/`：XUI 声明式界面编译器与示例。
- `XING.md`、`XUI.md`：语言与界面说明。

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

## 4. 常见问题

- **画面黑屏**：确认 VNC Viewer 连接的是 `127.0.0.1:5901`，并等待 QEMU 完成引导。
- **手机卡顿**：Android 上通常只能使用 TCG 软件模拟；可关闭其他后台应用，或在 ARM64 Linux 主机使用 KVM。
- **没有键盘**：VNC Viewer 可唤起软键盘；桌面终端也支持 virtio-keyboard 输入。
- **退出 QEMU**：在 Aster OS 终端执行 `poweroff`，或直接关闭 QEMU/VNC 会话。
- **SD 卡/真机**：Termux 包是 QEMU 运行包；树莓派真机刷写请使用 `aster-os-1.0.6-sdcard.img.xz` 和 `tools/flash_pi.py`。

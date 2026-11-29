#!/bin/sh
# 把 Aster OS 的启动载荷打成一个 ISO9660 发行盘（Rock Ridge，LongName 打开）
# 用法： sh tools/mkiso.sh <输出.iso>
# 依赖：xorriso、build/kernel8.img、build/aster-boot.elf、build/aster.img
set -e
OUT=${1:-dist/aster-os-0.9.0.iso}
B=build
ROOT=$(mktemp -d)
trap 'rm -rf "$ROOT"' EXIT

mkdir -p "$ROOT/boot" "$ROOT/disk"
cp "$B/kernel8-rpi3.img" "$ROOT/boot/kernel8-rpi3.img"
cp "$B/aster-boot-virt.elf" "$ROOT/boot/aster-boot-virt.elf"
cp "$B/aster.img" "$ROOT/disk/aster-data.img"

cat > "$ROOT/README.txt" <<'TXT'
Aster OS 0.9.0 —— ARM64 原创操作系统（无 Linux / 无 BSD 代码）
署名：无定工作室 · programmingscience@foxmail.com

这个 ISO 是发行介质，里面装的是「启动载荷」，不是 UEFI 引导盘：
Aster 目前走裸机加载（QEMU -kernel 或树莓派 boot 分区），没有做 UEFI/GRUB 引导链。

目录:
  boot/kernel8-rpi3.img 树莓派 3B 用的扁平镜像（拷到 boot 分区改名 kernel8.img）
  boot/aster-boot-virt.elf  QEMU virt / 裸机 ELF（-kernel 直接加载）
  disk/aster-data.img   AsterFS 数据盘（图省事的话直接 -drive 挂上）

QEMU（x86 主机上跑 ARM64 需要 qemu-system-aarch64）:
  qemu-system-aarch64 -M virt -cpu cortex-a72 -m 512M -nographic \
    -global virtio-mmio.force-legacy=false \
    -drive if=none,file=disk/aster-data.img,format=raw,id=d0,file.locking=off,cache=writethrough \
    -device virtio-blk-device,drive=d0 -kernel boot/aster-boot-virt.elf

树莓派（3B / 4B，64 位）:
  把 boot/kernel8-rpi3.img 改名为 kernel8.img 放到 SD 卡 boot 分区，config.txt 里写 arm_64bit=1

进去以后先敲 help；进程/线程/库的验证命令: fork / cow / execd / waitz / thrd / libc
TXT

( cd "$ROOT" && find . -type f ! -name SHA256SUMS -exec sha256sum {} + | sort -k2 > SHA256SUMS )
cat "$ROOT/SHA256SUMS"

xorriso -as mkisofs -R -J -V ASTEROS -o "$OUT" "$ROOT" >/dev/null
echo "[ISO] $OUT $(stat -c%s "$OUT") bytes"

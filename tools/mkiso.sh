#!/bin/sh
# 把 Aster OS 的启动载荷与刷写工具打成 ISO9660 发行盘（Rock Ridge + LongName）。
# 用法： sh tools/mkiso.sh <输出.iso> [版本]
# 注意：这是 ARM64 裸机发行介质，不是 UEFI/GRUB 可引导 ISO；树莓派请用 SD 镜像。
set -e
VER=${2:-$(cat VERSION 2>/dev/null || echo 0.0.0)}
OUT=${1:-dist/aster-os-$VER.iso}
B=build
ROOT=$(mktemp -d)
trap 'rm -rf "$ROOT"' EXIT

mkdir -p "$ROOT/boot" "$ROOT/disk" "$ROOT/tools"
cp -f "$B/aster.img" "$ROOT/disk/aster-data.img" 2>/dev/null || true
cp -f tools/flash_pi.py tools/mksdcard.py tools/flash_boot.py "$ROOT/tools/" 2>/dev/null || true

cat > "$ROOT/README.txt" <<TXT
Aster OS ${VER} —— ARM64 原创操作系统（无 Linux / 无 BSD 代码）
署名：无定工作室 · programmingscience@foxmail.com

这个 ISO 是发行介质，不是 UEFI 引导盘：Aster 走裸机加载，引导器
（Aster Boot）已从 ISO / 数据盘里彻底剥离，单独作为发行资产发布：
  dist/aster-boot-<版本>-arm64.tar.gz
里面是 virt 的 ELF、树莓派的 aster-boot.bin 和 SHA256SUMS。
QEMU 直接用 -kernel 指向那个 ELF；树莓派用 tools/flash_boot.py 单独写引导器。

目录:
  disk/aster-data.img       AsterFS 数据盘（可直接 -drive 挂上）
  tools/flash_pi.py         树莓派一键刷入工具（CLI + Tk 图形界面）
  tools/mksdcard.py         双分区 SD 镜像构建脚本

树莓派一键刷入:
  python3 tools/flash_pi.py --list
  sudo python3 tools/flash_pi.py --image aster-os-${VER}-sdcard.img --device /dev/sdX --yes --verify
  python3 tools/flash_pi.py --gui

QEMU（x86 主机上跑 ARM64 需要 qemu-system-aarch64）:
  qemu-system-aarch64 -M virt -cpu cortex-a72 -m 512M -nographic \\
    -global virtio-mmio.force-legacy=false \\
    -drive if=none,file=disk/aster-data.img,format=raw,id=d0,file.locking=off,cache=writethrough \\
    -device virtio-blk-device,drive=d0 -kernel aster-boot-virt.elf

树莓派（3B / 4B，64 位）:
  推荐直接使用 aster-os-${VER}-sdcard.img，用 flash_pi.py 写入 SD 卡。
  手工方式：先用 dist/aster-boot-<版本>-arm64.tar.gz 里的引导器写 FAT32 boot
  分区（config.txt 写 arm_64bit=1），内核由引导器从 AsterFS 分区读。
TXT

( cd "$ROOT" && find . -type f ! -name SHA256SUMS -exec sha256sum {} + | sort -k2 > SHA256SUMS )
python3 tools/mkiso.py "$OUT" "$ROOT" ASTEROS

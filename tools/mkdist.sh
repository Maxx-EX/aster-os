#!/bin/sh
# 一键出两个发行镜像：dist/aster-os-<ver>.iso（发行盘）与 dist/aster-os-<ver>-sdcard.img（烧卡盘）
# 用法： sh tools/mkdist.sh [版本]
set -e
cd "$(dirname "$0")/.."
VER=${1:-0.9.0}
export PATH="$HOME/.cargo/bin:$PATH"
B=build

# 1) 树莓派 3B 镜像：先出 rpi3 版 kernel8，再存一份（后面 make image 会覆盖 aster-boot.elf）
make sdcard
cp "$B/kernel8.img" "$B/kernel8-rpi3.img"

# 2) virt 版 ELF：恢复默认 BOARD，供 QEMU -kernel
make image
cp "$B/aster-boot.elf" "$B/aster-boot-virt.elf"

# 3) 发行 ISO
mkdir -p dist
sh tools/mkiso.sh "dist/aster-os-$VER.iso"

# 4) 烧卡镜像
cp "$B/aster-sdcard.img" "dist/aster-os-$VER-sdcard.img"

cd dist
sha256sum "aster-os-$VER.iso" "aster-os-$VER-sdcard.img" > "aster-os-$VER.sha256"
echo "[DIST] $(cat "aster-os-$VER.sha256")"

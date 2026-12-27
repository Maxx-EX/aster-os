#!/bin/sh
# 一键出当前版本发行物：
#   dist/aster-os-<ver>-sdcard.img(.xz)  树莓派双分区 SD 镜像
#   dist/aster-os-<ver>-virt.img         QEMU virt AsterFS 数据盘
#   dist/aster-os-<ver>.iso              启动载荷/工具发行 ISO
# 用法： sh tools/mkdist.sh [版本]
set -e
cd "$(dirname "$0")/.."
VER=${1:-$(cat VERSION 2>/dev/null || echo 0.0.0)}
export PATH="$HOME/.cargo/bin:$PATH"
for d in "$HOME/.local/opt/aarch64/bin" "$HOME/.local/opt/dosfstools/sbin" "$HOME/.local/opt/mtools/usr/bin"; do
  [ -d "$d" ] && PATH="$d:$PATH"
done
export PATH
if ! command -v aarch64-linux-gnu-gcc >/dev/null 2>&1 && command -v aarch64-none-elf-gcc >/dev/null 2>&1; then
  export CROSS=aarch64-none-elf
  export ASTER_CC=aarch64-none-elf-gcc
  export ASTER_AR=aarch64-none-elf-ar
fi
B=build

# 1) virt AsterFS 数据盘（用户程序、.xui、星语示例都在里面）
make img

# 2) 树莓派 3B 双分区 SD 镜像：MBR + FAT32 boot + AsterFS p2
make sdcard
cp "$B/kernel8.img" "$B/kernel8-rpi3.img"
# 树莓派的纯引导器（无内嵌内核）单独留一份：boot 分区只放它，内核在 AsterFS 分区
make BOARD=rpi3 rpi3-boot-disk
"$CROSS-objcopy" -O binary "$B/aster-boot-rpi3-disk.elf" "$B/aster-boot-rpi3.bin"
"$CROSS-objcopy" -O binary "$B/aster-boot-rpi3-disk.elf" "$B/aster-boot-rpi3-disk.bin"

# 3) 恢复 virt 版 ELF，供 QEMU -kernel 与 ISO 使用
make image
grep -q 'EX3-5994491FACE50680-CF53DC009337BDCD' kernel/src/ex3.rs || {
  echo "[DIST] qemu EX3 未恢复，拒绝打包" >&2
  exit 1
}
cp "$B/aster-boot.elf" "$B/aster-boot-virt.elf"
make boot-disk

# 3.5) 引导器单独发行（ISO / 数据盘里都不再包含它）
mkdir -p "dist/boot-$VER/tools"
cp "$B/aster-boot-virt.elf" "dist/boot-$VER/aster-boot-virt.elf"
[ -f "$B/aster-boot-disk.elf" ] && cp "$B/aster-boot-disk.elf" "dist/boot-$VER/aster-boot-virt-disk.elf"
[ -f "$B/aster-boot-rpi3.bin" ] && cp "$B/aster-boot-rpi3.bin" "dist/boot-$VER/aster-boot-rpi3.bin"
cp tools/flash_boot.py "dist/boot-$VER/tools/"
printf '%s\n' "$VER" > "dist/boot-$VER/VERSION"
( cd "dist/boot-$VER" && sha256sum VERSION *.elf *.bin > SHA256SUMS )
tar -czf "dist/aster-boot-$VER-arm64.tar.gz" -C "dist/boot-$VER" .

# 4) 发行 ISO
mkdir -p dist
sh tools/mkiso.sh "dist/aster-os-$VER.iso" "$VER"

# 5) 复制 raw 镜像并压缩 SD 卡
cp "$B/aster-sdcard.img" "dist/aster-os-$VER-sdcard.img"
cp "$B/aster.img" "dist/aster-os-$VER-virt.img"
xz -f -9 -T0 "dist/aster-os-$VER-sdcard.img"

# 6) ELF / Termux / 源码包
sh tools/mkrelease.sh "$VER"

# 7) 完整 SDK + 独立星语工具链包
sh tools/mksdk.sh "$VER"

# 7.5) Termux 专用 deb 与一键安装器
sh tools/mktermuxdeb.sh "$VER"

# 8) 显式平台命名的主机工具链资产
cp "dist/aster-xing-$VER-windows.zip" "dist/aster-os-$VER-windows-xing.zip"
cp "dist/aster-xing-$VER-linux.tar.gz" "dist/aster-os-$VER-linux-xing.tar.gz"

cd dist
sha256sum "aster-os-$VER.iso" "aster-os-$VER-sdcard.img.xz" "aster-os-$VER-virt.img" \
  "aster-$VER-elf.tar.gz" "aster-$VER-linux.tar.gz" "aster-$VER-termux.zip" "aster-os-$VER-src.tar.gz" \
  "aster-sdk-$VER-toolchains.tar.gz" "aster-xing-$VER.tar.gz" "aster-os-$VER-windows-xing.zip" \
  "aster-os-$VER-linux-xing.tar.gz" \
  "aster-xing_${VER}_aarch64.deb" "aster-os-termux_${VER}_aarch64.deb" \
  "aster-termux-installer-$VER.sh" \
  > "aster-os-$VER.sha256"
sha256sum "aster-sdk-$VER-toolchains.tar.gz" "aster-xing-$VER.tar.gz" \
  "aster-xing-$VER-linux.tar.gz" "aster-xing-$VER-windows.zip" "aster-xing-$VER-termux.zip" \
  "aster-xing-$VER-all-platforms.zip" \
  "aster-xing_${VER}_aarch64.deb" "aster-os-termux_${VER}_aarch64.deb" \
  "aster-termux-installer-$VER.sh" > "aster-$VER-packages.sha256"
echo "[DIST] $(ls -lh aster-os-$VER.iso aster-os-$VER-sdcard.img.xz aster-os-$VER-virt.img aster-$VER-elf.tar.gz aster-$VER-linux.tar.gz aster-$VER-termux.zip aster-os-$VER-src.tar.gz aster-sdk-$VER-toolchains.tar.gz aster-xing-$VER.tar.gz aster-os-$VER-windows-xing.zip aster-os-$VER-linux-xing.tar.gz | awk '{print $9, $5}')"

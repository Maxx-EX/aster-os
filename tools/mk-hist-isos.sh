#!/bin/sh
# 把 GitHub Release 上的历史版本资产封装成 ISO9660 发行介质。
# 用法: sh tools/mk-hist-isos.sh [v1.0.1 v1.0.0 ...]
# 注意：这些 ISO 是归档/交付介质，不是 UEFI 引导盘；ARM64 裸机请用 SD 镜像或 -kernel。
set -e
cd "$(dirname "$0")/.."
VERSIONS=${*:-"v1.0.1 v1.0.0 v0.9.7 v0.9.6"}
mkdir -p dist build/hist build/iso-stage

for v in $VERSIONS; do
  echo "[HIST] $v"
  mkdir -p "build/hist/$v"
  GH_TOKEN="${GH_TOKEN:-}" gh release download "$v" -R Maxx-EX/aster-os \
    -D "build/hist/$v" --pattern '*' >/dev/null 2>&1 || true

  stage="build/iso-stage/$v"
  rm -rf "$stage"
  mkdir -p "$stage/release"
  cp -a "build/hist/$v/." "$stage/release/" 2>/dev/null || true

  cat > "$stage/README.txt" <<TXT
Aster OS $v 历史发行归档

本 ISO 由 tools/mk-hist-isos.sh 从 GitHub Release 资产原样封装，
用于离线保存源码、ELF、Termux 包、树莓派镜像与 SDK 工具链。

它不是 UEFI/GRUB 可引导 ISO。Aster OS 是 ARM64 原创裸机系统：
- QEMU virt：qemu-system-aarch64 -M virt -kernel <boot elf>
- 树莓派：把 kernel8.img 放到 FAT32 boot 分区，或写入 sdcard.img
TXT

  python3 tools/mkiso.py "dist/aster-os-$v-release.iso" "$stage" "ASTER$(echo "$v" | tr -d '.v')"
done

if [ -f dist/aster-os-0.9.0.iso ]; then
  cp -f dist/aster-os-0.9.0.iso dist/aster-os-v0.9.0-release.iso
  echo "[HIST] v0.9.0 复用已有 ISO: dist/aster-os-v0.9.0-release.iso"
fi

ls -lh dist/aster-os-*-release.iso

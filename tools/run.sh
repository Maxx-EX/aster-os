#!/bin/sh
# Aster OS 本地 QEMU 启动脚本（Linux / macOS）
# 有图形环境时直接开窗口；无图形环境（云主机/SSH）时走 VNC 127.0.0.1:5901。
set -e
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
if [ -f "$SCRIPT_DIR/aster-boot.elf" ]; then
  cd "$SCRIPT_DIR"
else
  cd "$SCRIPT_DIR/.."
fi

QEMU=${QEMU:-qemu-system-aarch64}
command -v "$QEMU" >/dev/null 2>&1 || {
  echo "缺少 qemu-system-aarch64：Debian/Ubuntu 可安装 qemu-system-arm，macOS 可用 brew install qemu" >&2
  exit 1
}
[ -f aster-boot.elf ] || { echo "缺少 aster-boot.elf，请先执行 make image" >&2; exit 1; }
[ -f aster-data.img ] || { echo "缺少 aster-data.img，请先执行 make img" >&2; exit 1; }
BOOT_ELF=aster-boot.elf
DATA_IMG=aster-data.img

# x86 主机模拟 ARM64 时只能用 TCG；ARM64 主机且有 /dev/kvm 时优先 KVM。
ACCEL_ARG=""
if [ "$(uname -m)" = "aarch64" ] && [ -e /dev/kvm ]; then
  ACCEL_ARG="-accel kvm"
elif "$QEMU" -accel tcg,thread=multi -help >/dev/null 2>&1; then
  ACCEL_ARG="-accel tcg,thread=multi"
fi

COMMON="-M virt -cpu cortex-a72 -m 512M -smp 1 $ACCEL_ARG
 -global virtio-mmio.force-legacy=false
 -kernel aster-boot.elf
 -drive if=none,file=$DATA_IMG,format=raw,id=d0,file.locking=off,cache=writethrough
 -device virtio-blk-device,drive=d0
 -device virtio-gpu-pci -device virtio-keyboard-device -device virtio-tablet-device"

if [ -n "$DISPLAY" ] || [ "$(uname)" = "Darwin" ]; then
  exec $QEMU $COMMON -serial mon:stdio
fi

echo "无图形环境：VNC 已开在 127.0.0.1:5901（客户端连接 localhost:5901）"
exec $QEMU $COMMON -display none -vnc 127.0.0.1:1 -serial mon:stdio

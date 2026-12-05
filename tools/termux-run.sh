#!/data/data/com.termux/files/usr/bin/sh
# Aster OS Termux 启动脚本：qemu-system-aarch64 或 qemu-system-aarch64-headless 均可
# 手机上查看画面：安装 VNC Viewer，连接 127.0.0.1:5901。
set -e
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
if [ -f "$SCRIPT_DIR/aster-boot.elf" ]; then
  cd "$SCRIPT_DIR"
else
  cd "$SCRIPT_DIR/.."
fi

if [ -z "${QEMU:-}" ] || ! command -v "${QEMU:-qemu-system-aarch64}" >/dev/null 2>&1; then
  for candidate in qemu-system-aarch64 qemu-system-aarch64-headless; do
    if command -v "$candidate" >/dev/null 2>&1; then
      QEMU="$candidate"
      break
    fi
  done
fi
QEMU="${QEMU:-qemu-system-aarch64}"
command -v "$QEMU" >/dev/null 2>&1 || {
  echo "缺少 QEMU：qemu-system-aarch64 或 qemu-system-aarch64-headless 均可；未安装时执行 pkg install qemu-system-aarch64-headless" >&2
  exit 1
}
[ -f aster-boot.elf ] || { echo "缺少 aster-boot.elf" >&2; exit 1; }
[ -f aster-data.img ] || { echo "缺少 aster-data.img" >&2; exit 1; }
BOOT_ELF=aster-boot.elf
DATA_IMG=aster-data.img

ACCEL_ARG=""
if "$QEMU" -accel tcg,thread=multi -help >/dev/null 2>&1; then
  ACCEL_ARG="-accel tcg,thread=multi"
fi

echo "Aster OS Termux：VNC 127.0.0.1:5901，串口日志 /sdcard/aster.log"
echo "进入桌面后点击「星语」，或在终端执行 launch xide"
exec $QEMU -M virt -cpu cortex-a72 -m 512M -smp 1 $ACCEL_ARG \
  -global virtio-mmio.force-legacy=false \
  -kernel aster-boot.elf \
  -drive if=none,file=$DATA_IMG,format=raw,id=d0,file.locking=off,cache=writethrough \
  -device virtio-blk-device,drive=d0 \
  -device virtio-gpu-pci -device virtio-keyboard-device -device virtio-tablet-device \
  -vnc 127.0.0.1:1 -serial file:/sdcard/aster.log

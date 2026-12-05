#!/bin/sh
# 出 1.0.x 发行包：ELF / Termux / 源码 / 多语言 SDK
set -e
cd "$(dirname "$0")/.."
VER=${1:-1.0.3}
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
make boot >/dev/null
make sign >/dev/null
make img >/dev/null
S=dist/pk/aster-elf
mkdir -p "$S/tools" dist
cp build/aster-boot.elf "$S/"
cp build/aster.img "$S/aster-data.img"
cp build/kernel8.img "$S/kernel8-rpi3.img" 2>/dev/null || true
cp dist/xing/xide.png "$S/" 2>/dev/null || true
cp dist/xing/*.xn "$S/" 2>/dev/null || true
cp docs/XING.md docs/SDK.md docs/FORMATS.md docs/PATCH.md docs/TLS.md "$S/" 2>/dev/null || true
cp README.md "$S/" 2>/dev/null || true
cp tools/flash_pi.py tools/mksdcard.py "$S/tools/"
cp user/*.asp "$S/" 2>/dev/null || true
cp user/helloapp.elf user/aedit.asp "$S/" 2>/dev/null || true
cp build/user/*.elf "$S/" 2>/dev/null || true
cp build/user/*.asp "$S/" 2>/dev/null || true
cp build/tools/*.elf "$S/" 2>/dev/null || true
cp build/tools/*.so "$S/" 2>/dev/null || true

# 启动脚本里的版本号同步到当前发行版
sed -i "s/Aster 1\.0\.[0-9]\+/Aster $VER/g" "$S/run.sh" "$S/termux-run.sh" 2>/dev/null || true

cd dist
DIST_DIR="$PWD"
rm -f "aster-$VER-elf.tar.gz" "aster-$VER-termux.zip"
tar czf "aster-$VER-elf.tar.gz" -C pk aster-elf
rm -rf /tmp/aster-release-tm
mkdir -p /tmp/aster-release-tm
cp -a pk/aster-elf /tmp/aster-release-tm/aster-elf
(cd /tmp/aster-release-tm && zip -qr "$DIST_DIR/aster-$VER-termux.zip" aster-elf)
cd ..
sh tools/get-src.sh "$VER" 2>/dev/null || tar czf "dist/aster-os-$VER-src.tar.gz" --exclude=build --exclude=dist --exclude=.git .
cd dist
sha256sum "aster-$VER-elf.tar.gz" "aster-$VER-termux.zip" "aster-os-$VER-src.tar.gz" > "aster-$VER-packages.sha256"
echo "[DIST] $(ls -lh aster-$VER-elf.tar.gz aster-$VER-termux.zip aster-os-$VER-src.tar.gz | awk '{print $9,$5}')"

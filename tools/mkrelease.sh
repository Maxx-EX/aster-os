#!/bin/sh
# 出 1.0.x 发行包：ELF / Termux / 源码 / 多语言 SDK
set -e
cd "$(dirname "$0")/.."
VER=${1:-1.0.1}
export PATH="$HOME/.cargo/bin:$PATH"
make boot >/dev/null; make sign >/dev/null; make img >/dev/null
S=dist/pk/aster-elf
mkdir -p "$S" dist
cp build/aster-boot.elf "$S/"
cp build/aster.img "$S/aster-data.img"
cp dist/xing/xide.png "$S/"
cp dist/xing/*.xn "$S/"
cp docs/XING.md docs/SDK.md docs/FORMATS.md docs/PATCH.md docs/TLS.md "$S/"
cp user/*.asp "$S/" 2>/dev/null || true
cp user/helloapp.elf user/aedit.asp "$S/" 2>/dev/null || true
cd dist
tar czf "aster-$VER-elf.tar.gz" -C pk aster-elf
rm -rf /tmp/tm; cp -r pk/aster-elf /tmp/tm
cp /tmp/tm/run.sh /tmp/tm/termux-run.sh 2>/dev/null || true
(cd /tmp && zip -qr "/home/user/Doubao/chats/38456625919635970/aster-os/dist/aster-$VER-termux.zip" tm && true)
cd ..
sh tools/get-src.sh "$VER" 2>/dev/null || tar czf "dist/aster-os-$VER-src.tar.gz" --exclude=build --exclude=dist --exclude=.git .
echo "[DIST] $(ls -l dist/aster-$VER-*.tar.gz dist/aster-$VER-*.zip | wc -l) files"

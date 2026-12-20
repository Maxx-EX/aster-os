#!/bin/sh
# 出 1.0.x 发行包：ELF / Termux / 源码 / 多语言 SDK
set -e
cd "$(dirname "$0")/.."
VER=${1:-$(cat VERSION 2>/dev/null || echo 0.0.0)}
export PATH="$HOME/.cargo/bin:$PATH"
for d in "$HOME/.local/opt/aarch64/bin" "$HOME/.local/opt/dosfstools/sbin" "$HOME/.local/opt/mtools/usr/bin"; do
  [ -d "$d" ] && PATH="$d:$PATH"
done
export PATH

# 可复现打包：同源码同参数得到逐字节一致的 tar.gz（排序、去时间戳、uid/gid 归零）。
# 顺带用 gzip -9n，比默认 -6 更小；zip 用 -9 -X 去掉额外属性。
pack_tar() { # pack_tar <out.tar.gz> <base_dir> <entry>
  tar --sort=name --mtime='UTC 2020-01-01' --owner=0 --group=0 --numeric-owner \
      -cf - -C "$2" "$3" | gzip -9n -c > "$1"
}
pack_zip() { # pack_zip <out.zip> <base_dir> <entry>
  ( cd "$2" && rm -f "$1.tmp" && zip -qr -9 -X "$1.tmp" "$3" && mv "$1.tmp" "$1" )
}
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
cp tools/run.sh tools/termux-run.sh "$S/"
cp packaging/termux-install.sh "$S/install-termux.sh"
chmod +x "$S/run.sh" "$S/termux-run.sh" "$S/install-termux.sh"

# Termux / 星语适配目录：预编译 .asp、.xn 源码、编译器与离线 sysroot
mkdir -p "$S/xing/examples" "$S/xing/sysroot" "$S/xing/xui"
cp dist/xing/*.asp "$S/" 2>/dev/null || true
cp dist/xing/*.asp "$S/xing/" 2>/dev/null || true
cp examples/*.xn "$S/xing/examples/" 2>/dev/null || true
cp examples/*.xui "$S/xing/xui/" 2>/dev/null || true
cp tools/xingc.py tools/xingrun.py tools/xing.py tools/xing_editor.py \
   tools/xing_lexicon.py tools/test-xing.py "$S/xing/"
cp tools/xui.py "$S/xing/xui/xui.py"
cp packaging/xing packaging/xing.bat packaging/xing-editor.bat packaging/termux-xing.sh packaging/termux-install.sh "$S/xing/"
chmod +x "$S/xing/xing" "$S/xing/termux-xing.sh" "$S/xing/termux-install.sh"
cp libc/aster_user.ld "$S/xing/sysroot/aster_user.ld"
cp build/libc/start.o build/libc/libasterlibc.a "$S/xing/sysroot/" 2>/dev/null || true
cp docs/XING.md docs/XUI.md docs/XING-LEXICON.md docs/PLATFORM.md "$S/xing/" 2>/dev/null || true
cp tools/sdk-readme.md "$S/SDK-README.md" 2>/dev/null || true
cp termux-run/TERMUX.md "$S/TERMUX.md" 2>/dev/null || true
cp termux-run/README.txt "$S/TERMUX-README.txt" 2>/dev/null || true

# 启动脚本里的版本号同步到当前发行版
sed -i "s/Aster 1\.0\.[0-9]\+/Aster $VER/g" "$S/run.sh" "$S/termux-run.sh" 2>/dev/null || true

cd dist
DIST_DIR="$PWD"
rm -f "aster-$VER-elf.tar.gz" "aster-$VER-termux.zip"
pack_tar "$DIST_DIR/aster-$VER-elf.tar.gz" pk aster-elf
cp "aster-$VER-elf.tar.gz" "aster-$VER-linux.tar.gz"
rm -rf /tmp/aster-release-tm
mkdir -p /tmp/aster-release-tm
cp -a pk/aster-elf /tmp/aster-release-tm/aster-elf
pack_zip "$DIST_DIR/aster-$VER-termux.zip" /tmp/aster-release-tm aster-elf
cd ..
sh tools/get-src.sh "$VER" 2>/dev/null || tar --sort=name --mtime='UTC 2020-01-01' --owner=0 --group=0 --numeric-owner \
      --exclude=build --exclude=dist --exclude=.git --exclude=kernel/target \
      --exclude=keys --exclude='*.pem' --exclude='*.key' --exclude='boot/keys' \
      -cf - . | gzip -9n -c > "dist/aster-os-$VER-src.tar.gz"
cd dist
sha256sum "aster-$VER-elf.tar.gz" "aster-$VER-linux.tar.gz" "aster-$VER-termux.zip" "aster-os-$VER-src.tar.gz" > "aster-$VER-packages.sha256"
echo "[DIST] $(ls -lh aster-$VER-elf.tar.gz aster-$VER-linux.tar.gz aster-$VER-termux.zip aster-os-$VER-src.tar.gz | awk '{print $9,$5}')"

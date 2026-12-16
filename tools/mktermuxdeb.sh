#!/bin/sh
# 生成 Termux 专用 .deb 包：
#   dist/aster-xing_<ver>_aarch64.deb
#   dist/aster-os-termux_<ver>_aarch64.deb
# 用法：sh tools/mktermuxdeb.sh [版本]
set -eu
cd "$(dirname "$0")/.."
VER=${1:-$(cat VERSION 2>/dev/null || echo 0.0.0)}
DIST=dist
PREFIX=/data/data/com.termux/files/usr
STAGE="$DIST/termux-deb"
XING_SRC="$DIST/aster-xing-$VER-termux"
OS_SRC="$DIST/pk/aster-elf"

if [ ! -d "$XING_SRC" ]; then
  echo "缺少 $XING_SRC，请先运行 sh tools/mksdk.sh $VER" >&2
  exit 1
fi
if [ ! -d "$OS_SRC" ]; then
  echo "缺少 $OS_SRC，请先运行 sh tools/mkrelease.sh $VER" >&2
  exit 1
fi
if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "缺少 dpkg-deb；Debian/Ubuntu 可执行 pkg install dpkg-dev 或 apt install dpkg-dev" >&2
  exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/xing/DEBIAN" "$STAGE/os/DEBIAN"

# 1) 星语工具链 deb
XING_ROOT="$STAGE/xing$PREFIX/opt/aster-xing"
XING_BIN="$STAGE/xing$PREFIX/bin"
mkdir -p "$XING_ROOT" "$XING_BIN"
cp -a "$XING_SRC/." "$XING_ROOT/"
cp packaging/termux-install.sh "$XING_ROOT/install-termux.sh"
chmod 755 "$XING_ROOT/install-termux.sh" "$XING_ROOT/xing" "$XING_ROOT/termux-xing.sh"
ln -sfn "../opt/aster-xing/xing" "$XING_BIN/xing"
ln -sfn "../opt/aster-xing/xing" "$XING_BIN/aster-xing"

cat > "$STAGE/xing/DEBIAN/control" <<EOF
Package: aster-xing
Version: $VER
Architecture: aarch64
Maintainer: Maxx-EX <maxx-ex@users.noreply.github.com>
Depends: python
Recommends: clang, binutils, python-tk
Section: devel
Priority: optional
Homepage: https://github.com/Maxx-EX/aster-os
Description: Aster OS Xingyu toolchain for Termux
 Xingyu compiler, tree-walking interpreter, unified CLI, Tkinter writer,
 XUI compiler, sysroot, examples and Markdown documentation.
 The package installs under $PREFIX/opt/aster-xing and provides xing.
EOF

cat > "$STAGE/xing/DEBIAN/postinst" <<'EOF'
#!/data/data/com.termux/files/usr/bin/sh
set -e
PREFIX=/data/data/com.termux/files/usr
mkdir -p "$PREFIX/bin"
for name in xing aster-xing; do
  ln -sfn "$PREFIX/opt/aster-xing/xing" "$PREFIX/bin/$name"
done
chmod 755 "$PREFIX/opt/aster-xing/xing" "$PREFIX/opt/aster-xing/termux-xing.sh"
EOF
chmod 755 "$STAGE/xing/DEBIAN/postinst"

dpkg-deb --root-owner-group -b "$STAGE/xing" "$DIST/aster-xing_${VER}_aarch64.deb"

# 2) Aster OS Termux QEMU 运行包 deb
OS_ROOT="$STAGE/os$PREFIX/opt/aster-os"
OS_BIN="$STAGE/os$PREFIX/bin"
mkdir -p "$OS_ROOT" "$OS_BIN"
cp -a "$OS_SRC/." "$OS_ROOT/"
cp tools/termux-run.sh "$OS_ROOT/termux-run.sh"
cp packaging/termux-install.sh "$OS_ROOT/install-termux.sh"
chmod 755 "$OS_ROOT/install-termux.sh" "$OS_ROOT/termux-run.sh"
ln -sfn "../opt/aster-os/termux-run.sh" "$OS_BIN/aster-os"
ln -sfn "../opt/aster-os/termux-run.sh" "$OS_BIN/aster"

cat > "$STAGE/os/DEBIAN/control" <<EOF
Package: aster-os-termux
Version: $VER
Architecture: aarch64
Maintainer: Maxx-EX <maxx-ex@users.noreply.github.com>
Depends: python, unzip, qemu-system-aarch64-headless | qemu-system-aarch64
Recommends: python-tk
Section: emulators
Priority: optional
Homepage: https://github.com/Maxx-EX/aster-os
Description: Aster OS QEMU runtime for Termux
 Aster OS ARM64 boot payload, AsterFS data image, Termux QEMU launcher,
 VNC instructions, Xingyu sources and prebuilt .asp applications.
 The package installs under $PREFIX/opt/aster-os and provides aster-os and aster.
EOF

cat > "$STAGE/os/DEBIAN/postinst" <<'EOF'
#!/data/data/com.termux/files/usr/bin/sh
set -e
PREFIX=/data/data/com.termux/files/usr
mkdir -p "$PREFIX/bin"
for name in aster-os aster; do
  ln -sfn "$PREFIX/opt/aster-os/termux-run.sh" "$PREFIX/bin/$name"
done
chmod 755 "$PREFIX/opt/aster-os/termux-run.sh"
EOF
chmod 755 "$STAGE/os/DEBIAN/postinst"

dpkg-deb --root-owner-group -b "$STAGE/os" "$DIST/aster-os-termux_${VER}_aarch64.deb"

# 3) 独立安装器，方便直接下载到手机执行
cp packaging/termux-install.sh "$DIST/aster-termux-installer-$VER.sh"
chmod 755 "$DIST/aster-termux-installer-$VER.sh"

echo "[TERMUX-DEB] $DIST/aster-xing_${VER}_aarch64.deb"
echo "[TERMUX-DEB] $DIST/aster-os-termux_${VER}_aarch64.deb"
echo "[TERMUX-DEB] $DIST/aster-termux-installer-$VER.sh"

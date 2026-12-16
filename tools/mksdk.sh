#!/bin/sh
# 生成 Aster OS 完整 SDK 与独立星语工具链包。
# 用法：sh tools/mksdk.sh [版本]
set -eu
cd "$(dirname "$0")/.."

# 可复现打包：同源码同参数得到逐字节一致的 tar.gz（排序、去时间戳、uid/gid 归零）。
# 顺带用 gzip -9n，比默认 -6 更小；zip 用 -9 -X 去掉额外属性。
pack_tar() { # pack_tar <out.tar.gz> <base_dir> <entry>
  tar --sort=name --mtime='UTC 2020-01-01' --owner=0 --group=0 --numeric-owner \
      -cf - -C "$2" "$3" | gzip -9n -c > "$1"
}
pack_zip() { # pack_zip <out.zip> <base_dir> <entry>
  ( cd "$2" && rm -f "$1.tmp" && zip -qr -9 -X "$1.tmp" "$3" && mv "$1.tmp" "$1" )
}

ROOT=$(pwd)
VER=${1:-$(cat VERSION 2>/dev/null || echo 0.0.0)}
export PATH="$HOME/.cargo/bin:$PATH"
for d in "$HOME/.local/opt/aarch64/bin" "$HOME/.local/opt/dosfstools/sbin" "$HOME/.local/opt/mtools/usr/bin"; do
  [ -d "$d" ] && PATH="$d:$PATH"
done
export PATH
if ! command -v aarch64-linux-gnu-gcc >/dev/null 2>&1 && command -v aarch64-none-elf-gcc >/dev/null 2>&1; then
  export CROSS=aarch64-none-elf
fi
# Makefile 用 $(CROSS)-gcc，因此 CROSS 不带尾横杠；aster-pkg/build.sh 用 ${CROSS}gcc，需要尾横杠。
MAKE_CROSS=${CROSS:-aarch64-linux-gnu}
case "$MAKE_CROSS" in
  *-) MAKE_CROSS=${MAKE_CROSS%?} ;;
esac
TOOL_CROSS="$MAKE_CROSS-"
export CROSS="$MAKE_CROSS"

SDK="dist/aster-sdk-$VER"
XPKG="dist/aster-xing-$VER"
rm -rf "$SDK" "$XPKG" \
  "dist/aster-sdk-$VER-toolchains.tar.gz" \
  "dist/aster-xing-$VER.tar.gz"
mkdir -p "$SDK/aster-pkg" "$SDK/aster-libc" "$SDK/xing/examples" \
  "$SDK/xing/sysroot" "$SDK/xing/xui" "$SDK/docs" "$SDK/tools" "$SDK/examples"

# 1) AsterLibc：头文件、源码、静态库、链接脚本、示例与构建脚本
make dist-libc >/dev/null
cp -a dist/asterlibc-0.1.0/. "$SDK/aster-libc/"

# 2) aster-pkg：包格式、pkgtool、多语言模板、统一构建入口与 SDK 头文件
if [ -d ../aster-pkg ]; then
  tar -C .. \
    --exclude='aster-pkg/.git' \
    --exclude='aster-pkg/toolchains/build' \
    --exclude='__pycache__' \
    --exclude='*.pyc' \
    -cf - aster-pkg | tar -C "$SDK" -xf -
fi

# 3) 星语编译器/解释器/编写器、示例、XUI 与可离线使用的 sysroot
cp tools/xingc.py tools/xingrun.py tools/xing.py tools/xing_editor.py \
   tools/xing_lexicon.py tools/test-xing.py "$SDK/xing/"
cp examples/*.xn "$SDK/xing/examples/"
cp examples/*.xui "$SDK/xing/xui/"
cp tools/xui.py "$SDK/xing/xui/xui.py"
cp docs/XUI.md "$SDK/xing/xui/XUI.md"
cp libc/aster_user.ld "$SDK/xing/sysroot/aster_user.ld"
cp build/libc/start.o "$SDK/xing/sysroot/start.o"
cp build/libc/libasterlibc.a "$SDK/xing/sysroot/libasterlibc.a"
cp docs/XING.md docs/XUI.md docs/XING-LEXICON.md docs/PLATFORM.md "$SDK/xing/"
cp packaging/xing packaging/xing.bat packaging/xing-editor.bat packaging/termux-xing.sh packaging/termux-install.sh "$SDK/xing/"
chmod +x "$SDK/xing/xing" "$SDK/xing/termux-xing.sh" "$SDK/xing/termux-install.sh"
[ -f dist/xing-0.3.0.tar.gz ] && cp dist/xing-0.3.0.tar.gz "$SDK/xing/xing-0.3.0.tar.gz"

# 4) 文档、脚本与示例
cp docs/SDK.md docs/XING.md docs/XUI.md docs/XING-LEXICON.md docs/PLATFORM.md docs/FORMATS.md docs/PATCH.md docs/TLS.md "$SDK/docs/"
cp README.md LICENSE "$SDK/" 2>/dev/null || true
cp tools/run.sh tools/termux-run.sh tools/flash_pi.py tools/mksdcard.py \
   tools/get-xing.sh tools/setup-env.sh tools/doctor.sh "$SDK/tools/" 2>/dev/null || true
chmod +x "$SDK/tools/"*.sh 2>/dev/null || true
cp examples/*.xn examples/demo.xui "$SDK/examples/" 2>/dev/null || true
cp tools/sdk-readme.md "$SDK/README-SDK.md"
echo "$VER" > "$SDK/VERSION"

# 5) 实际构建多语言模板，验证 SDK 可用；Rust 目标缺失时跳过但保留源码
if [ -d "$SDK/aster-pkg/toolchains" ]; then
  TC="$SDK/aster-pkg/toolchains"
  (
    cd "$TC"
    ASTER="$ROOT" SDK="$SDK/aster-pkg/sdk/include" CROSS="$TOOL_CROSS" OUT=build \
      sh ./build.sh c templates/c/main.c demo_c
    ASTER="$ROOT" SDK="$SDK/aster-pkg/sdk/include" CROSS="$TOOL_CROSS" OUT=build \
      sh ./build.sh cpp templates/cpp/main.cpp demo_cpp
    ASTER="$ROOT" SDK="$SDK/aster-pkg/sdk/include" CROSS="$TOOL_CROSS" OUT=build \
      sh ./build.sh asm templates/asm/main.s demo_asm
    ASTER="$ROOT" SDK="$SDK/aster-pkg/sdk/include" CROSS="$TOOL_CROSS" OUT=build \
      sh ./build.sh xn "$ROOT/examples/hello.xn" demo_xn
    if command -v rustc >/dev/null 2>&1 && rustup target list --installed 2>/dev/null | grep -q '^aarch64-unknown-none$'; then
      ASTER="$ROOT" SDK="$SDK/aster-pkg/sdk/include" CROSS="$TOOL_CROSS" OUT=build \
        sh ./build.sh rust templates/rust/main.rs demo_rust
    else
      echo "[SDK] 跳过 Rust 模板构建：缺少 aarch64-unknown-none 目标"
    fi
  )
fi

# 6) 独立星语包：编译器、解释器、编写器、示例、XUI、sysroot 与文档
mkdir -p "$XPKG"
cp -a "$SDK/xing/." "$XPKG/"
cp docs/XING.md "$XPKG/README-XING.md"
cp docs/PLATFORM.md "$XPKG/README-PLATFORM.md"
cp tools/sdk-readme.md "$XPKG/README-SDK.md"
echo "$VER" > "$XPKG/VERSION"

# 7) 多平台星语发行包
rm -rf "dist/aster-xing-$VER-windows" "dist/aster-xing-$VER-linux" "dist/aster-xing-$VER-termux"
cp -a "$XPKG" "dist/aster-xing-$VER-windows"
cp -a "$XPKG" "dist/aster-xing-$VER-linux"
cp -a "$XPKG" "dist/aster-xing-$VER-termux"
cp docs/PLATFORM.md "dist/aster-xing-$VER-windows/README-WINDOWS.md"
cp docs/PLATFORM.md "dist/aster-xing-$VER-linux/README-LINUX.md"
cp docs/PLATFORM.md "dist/aster-xing-$VER-termux/README-TERMUX.md"
rm -f "dist/aster-xing-$VER-windows/xing" "dist/aster-xing-$VER-windows/termux-xing.sh"
chmod +x "dist/aster-xing-$VER-linux/xing" "dist/aster-xing-$VER-linux/termux-xing.sh" \
         "dist/aster-xing-$VER-termux/xing" "dist/aster-xing-$VER-termux/termux-xing.sh"

pack_tar "$PWD/dist/aster-sdk-$VER-toolchains.tar.gz" dist "aster-sdk-$VER"
pack_tar "$PWD/dist/aster-xing-$VER.tar.gz" dist "aster-xing-$VER"
pack_tar "$PWD/dist/aster-xing-$VER-linux.tar.gz" dist "aster-xing-$VER-linux"
pack_zip "$PWD/dist/aster-xing-$VER-all-platforms.zip" dist "aster-xing-$VER"
pack_zip "$PWD/dist/aster-xing-$VER-windows.zip" dist "aster-xing-$VER-windows"
pack_zip "$PWD/dist/aster-xing-$VER-termux.zip" dist "aster-xing-$VER-termux"
echo "[SDK] dist/aster-sdk-$VER-toolchains.tar.gz $(du -h "dist/aster-sdk-$VER-toolchains.tar.gz" | cut -f1)"
echo "[XING] dist/aster-xing-$VER.tar.gz $(du -h "dist/aster-xing-$VER.tar.gz" | cut -f1)"
echo "[XING] windows/linux/termux packages ready"

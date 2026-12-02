#!/bin/sh
# get-xing.sh —— 一键装星语工具链（和 pkg 仓库里同一个包）
#
#   sh tools/get-xing.sh              # 装到 ~/.local/share/aster/xing，链到 ~/.local/bin/xingc
#   PREFIX=/opt/aster sh tools/get-xing.sh
#
# 做三件事：下载 → 校验 sha256 → 解包并建软链。失败即退出，不留半截文件。
set -e

SITE=${SITE:-http://xmwx.cc.cd}
PKG_PATH=${PKG_PATH:-/pkgs/toolchain/xing-0.2.0.tar.gz}
SHA=${SHA:-6d7aa172d7c102f83a9adec3764178e4a738374b771c7ae4cd0b46dc1afbbfc9}
PREFIX=${PREFIX:-$HOME/.local/share/aster/xing}
BIN=${BIN:-$HOME/.local/bin}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

echo "→ 下载 $SITE$PKG_PATH"
curl -fsSL --max-time 60 "$SITE$PKG_PATH" -o "$TMP/xing.tar.gz" || {
    echo "  下载失败：检查网络，或改用 https://github.com/Maxx-EX/aster-os 里的 tools/xingc.py" >&2
    exit 1
}

if command -v sha256sum >/dev/null 2>&1; then
    got=$(sha256sum "$TMP/xing.tar.gz" | cut -d' ' -f1)
else
    got=$(shasum -a 256 "$TMP/xing.tar.gz" | cut -d' ' -f1)
fi
if [ "$got" != "$SHA" ]; then
    echo "  校验不过：期望 $SHA，实际 $got（可能被缓存/代理改过，重试一次）" >&2
    exit 2
fi

mkdir -p "$PREFIX" "$BIN"
tar xzf "$TMP/xing.tar.gz" -C "$PREFIX" --strip-components=1
chmod +x "$PREFIX/xingc.py"
ln -sf "$PREFIX/xingc.py" "$BIN/xingc"

echo "✓ 星语 0.2.0 装好了：$PREFIX"
echo "  $BIN/xingc examples/hello.xn -o build/hello.asp --title hello"
echo "  （需要 aarch64-linux-gnu-gcc 与 aster-os 的 build/libc；缺了先跑 sh tools/setup-env.sh）"

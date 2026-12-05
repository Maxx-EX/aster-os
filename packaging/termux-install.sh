#!/data/data/com.termux/files/usr/bin/sh
# Aster OS v1.0.6 Termux 专用安装器
# 用法：
#   sh termux-install.sh all        # 安装 Aster OS QEMU 运行包 + 星语工具链（默认）
#   sh termux-install.sh os        # 只安装 Aster OS Termux 运行包
#   sh termux-install.sh xing      # 只安装星语工具链
#   ASTER_SKIP_PKG=1 sh termux-install.sh all   # 跳过 pkg 依赖安装
set -eu

VER="${ASTER_VERSION:-1.0.6}"
if [ -z "${PREFIX:-}" ]; then
  if [ -d /data/data/com.termux/files/usr ]; then
    PREFIX=/data/data/com.termux/files/usr
  else
    PREFIX="$HOME/.local"
  fi
fi
BIN_DIR="$PREFIX/bin"
OPT_DIR="$PREFIX/opt"
OS_DIR="$OPT_DIR/aster-os"
XING_DIR="$OPT_DIR/aster-xing"
BASE_URL="https://github.com/Maxx-EX/aster-os/releases/download/v$VER"
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
MODE="${1:-all}"

usage() {
  cat <<'EOF'
Aster OS Termux installer

Usage:
  sh termux-install.sh [all|os|xing]

Modes:
  all   Install Aster OS QEMU runtime and Xingyu toolchain (default)
  os    Install only the Aster OS Termux QEMU runtime
  xing  Install only the Xingyu compiler/interpreter/editor

Environment:
  ASTER_VERSION=1.0.6   Override release version
  ASTER_SKIP_PKG=1      Skip Termux pkg dependency installation
  PREFIX=/path          Override install prefix
EOF
}

if [ "$MODE" = "-h" ] || [ "$MODE" = "--help" ]; then
  usage
  exit 0
fi

pkg_is_installed() {
  pkg="$1"
  if command -v dpkg-query >/dev/null 2>&1; then
    dpkg-query -W -f='${Status}' "$pkg" 2>/dev/null | grep -q '^install ok installed$'
    return $?
  fi
  if command -v dpkg >/dev/null 2>&1; then
    dpkg -l "$pkg" 2>/dev/null | awk 'NR > 5 && $1 == "ii" { found = 1 } END { exit found ? 0 : 1 }'
    return $?
  fi
  return 1
}

qemu_present() {
  command -v qemu-system-aarch64 >/dev/null 2>&1 || \
  command -v qemu-system-aarch64-headless >/dev/null 2>&1 || \
  pkg_is_installed qemu-system-aarch64 || \
  pkg_is_installed qemu-system-aarch64-headless
}

pkg_ensure() {
  if [ "${ASTER_SKIP_PKG:-0}" = "1" ]; then
    return 0
  fi
  if ! command -v pkg >/dev/null 2>&1; then
    echo "WARN: pkg not found; install dependencies manually: $*" >&2
    return 0
  fi

  missing=""
  for pkg in "$@"; do
    if [ "$pkg" = "qemu-system-aarch64-headless" ] || [ "$pkg" = "qemu-system-aarch64" ]; then
      if qemu_present; then
        echo "[termux-install] QEMU already present; skip $pkg"
        continue
      fi
    fi
    if pkg_is_installed "$pkg"; then
      echo "[termux-install] $pkg already installed"
    else
      missing="$missing $pkg"
    fi
  done

  if [ -z "$missing" ]; then
    echo "[termux-install] requested packages are already present"
    return 0
  fi

  echo "[termux-install] pkg update"
  pkg update -y || echo "WARN: pkg update failed; continuing with existing package lists" >&2
  echo "[termux-install] pkg install$missing"
  pkg install -y $missing || echo "WARN: pkg install failed for:$missing" >&2
}

download_asset() {
  name="$1"
  dest="$2"
  if [ -f "$SCRIPT_DIR/$name" ]; then
    cp "$SCRIPT_DIR/$name" "$dest"
    return 0
  fi
  if [ -f "./$name" ]; then
    cp "./$name" "$dest"
    return 0
  fi
  if ! command -v curl >/dev/null 2>&1; then
    echo "ERROR: curl is required to download $name; run: pkg install curl" >&2
    exit 1
  fi
  echo "[termux-install] download $name"
  curl -fL --retry 2 --connect-timeout 20 -o "$dest" "$BASE_URL/$name"
}

extract_zip_to() {
  zip_file="$1"
  dest_dir="$2"
  tmp_dir=$(mktemp -d)
  trap 'rm -rf "$tmp_dir"' EXIT HUP INT TERM
  unzip -q -o "$zip_file" -d "$tmp_dir"
  mkdir -p "$dest_dir"
  source_dir="$tmp_dir"
  dir_count=$(find "$tmp_dir" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')
  if [ "$dir_count" = "1" ]; then
    source_dir=$(find "$tmp_dir" -mindepth 1 -maxdepth 1 -type d | head -n 1)
  fi
  cp -a "$source_dir/." "$dest_dir/"
  rm -rf "$tmp_dir"
  trap - EXIT HUP INT TERM
}

link_bin() {
  target="$1"
  link="$2"
  mkdir -p "$BIN_DIR"
  ln -sfn "$target" "$link"
}

install_os() {
  echo "[termux-install] Aster OS Termux runtime -> $OS_DIR"
  if qemu_present; then
    echo "[termux-install] detected existing QEMU; skip the conflicting QEMU variant"
  fi
  pkg_ensure python unzip qemu-system-aarch64-headless
  mkdir -p "$OS_DIR"
  if [ -f "$SCRIPT_DIR/aster-boot.elf" ]; then
    cp -a "$SCRIPT_DIR/." "$OS_DIR/"
  else
    tmp_zip=$(mktemp)
    download_asset "aster-$VER-termux.zip" "$tmp_zip"
    extract_zip_to "$tmp_zip" "$OS_DIR"
    rm -f "$tmp_zip"
  fi
  chmod +x "$OS_DIR/termux-run.sh"
  link_bin "$OS_DIR/termux-run.sh" "$BIN_DIR/aster-os"
  echo "[termux-install] done. Run: aster-os"
  echo "[termux-install] VNC: 127.0.0.1:5901; serial log: /sdcard/aster.log"
}

install_xing() {
  echo "[termux-install] Xingyu toolchain -> $XING_DIR"
  pkg_ensure python clang binutils
  mkdir -p "$XING_DIR"
  if [ -f "$SCRIPT_DIR/xing.py" ]; then
    cp -a "$SCRIPT_DIR/." "$XING_DIR/"
  else
    tmp_zip=$(mktemp)
    download_asset "aster-xing-$VER-termux.zip" "$tmp_zip"
    extract_zip_to "$tmp_zip" "$XING_DIR"
    rm -f "$tmp_zip"
  fi
  chmod +x "$XING_DIR/xing" "$XING_DIR/termux-xing.sh"
  link_bin "$XING_DIR/xing" "$BIN_DIR/xing"
  link_bin "$XING_DIR/xing" "$BIN_DIR/aster-xing"
  echo "[termux-install] done. Run: xing run examples/hello.xn"
  echo "[termux-install] Graphical editor needs python-tk; CLI works without it."
}

case "$MODE" in
  all)
    install_os
    install_xing
    ;;
  os)
    install_os
    ;;
  xing)
    install_xing
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac

echo "[termux-install] complete. PREFIX=$PREFIX"

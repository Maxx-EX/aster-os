#!/data/data/com.termux/files/usr/bin/sh
# Aster OS v1.0.8 Termux 专用安装器
# 用法：
#   sh termux-install.sh all        # 安装 Aster OS QEMU 运行包 + 星语工具链（默认）
#   sh termux-install.sh os          # 只安装 Aster OS Termux 运行包
#   sh termux-install.sh xing        # 只安装星语工具链
#   sh termux-install.sh --check     # 只体检环境，不改动任何文件
#   ASTER_SKIP_PKG=1 sh termux-install.sh all   # 跳过 pkg 依赖安装
set -eu

# 版本号优先取环境变量，其次从安装器文件名（aster-termux-installer-1.0.8.sh）推断，
# 最后落到本行常量。这样同一份脚本改名换版本也不用再手改内部逻辑。
VER="${ASTER_VERSION:-}"
if [ -z "$VER" ]; then
  case "$(basename "$0")" in
    aster-termux-installer-*.sh) VER=$(basename "$0" | sed 's/^aster-termux-installer-//; s/\.sh$//') ;;
  esac
fi
[ -n "$VER" ] || VER=$(cat "$(dirname "$0")"/../VERSION 2>/dev/null || echo 1.0.8)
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

REQUIRED_FAILED=0
OPTIONAL_FAILED=0
PKG_SKIPPED=0
FAILED_ITEMS=""
if [ "${ASTER_SKIP_PKG:-0}" = "1" ]; then
  PKG_SKIPPED=1
fi

usage() {
  cat <<'EOF'
Aster OS Termux installer

Usage:
  sh termux-install.sh [all|os|xing]
  sh termux-install.sh --check     # environment report only, no changes

Modes:
  all   Install Aster OS QEMU runtime and Xingyu toolchain (default)
  os    Install only the Aster OS Termux QEMU runtime
  xing  Install only the Xingyu compiler/interpreter/editor

Environment:
  ASTER_VERSION=1.0.8   Override release version
  ASTER_SKIP_PKG=1      Skip Termux pkg dependency installation
  PREFIX=/path          Override install prefix
EOF
}

if [ "$MODE" = "-h" ] || [ "$MODE" = "--help" ]; then
  usage
  exit 0
fi

# 只读体检：把「装不上到底是哪一环」一次说清楚，不改文件、不调 pkg。
run_check() {
  say() { printf '%-22s %s\n' "$1" "$2"; }
  ok=0; bad=0
  mark() { if [ "$2" = "1" ]; then ok=$((ok+1)); else bad=$((bad+1)); fi; }
  have() { command -v "$1" >/dev/null 2>&1 && echo 1 || echo 0; }

  echo "Aster Termux installer check · v$VER"
  say "script" "$SCRIPT_DIR"
  case "$PREFIX" in
    /data/data/com.termux/files/usr) say "prefix" "$PREFIX (Termux)" ;;
    *) say "prefix" "$PREFIX (非 Termux 前缀，仅本地调试用)" ;;
  esac

  # 真机 Termux 必须有 pkg；其他前缀（CI/桌面调试）只要 apt 在就算依赖管理可用
  p=$(have pkg); a=$(have apt)
  if [ "$PREFIX" = "/data/data/com.termux/files/usr" ]; then
    mark pkg "$p"
  elif [ "$p" = 1 ] || [ "$a" = 1 ]; then
    mark pkg 1
  else
    mark pkg 0
  fi
  say "pkg" "$([ "$p" = 1 ] && pkg --version 2>/dev/null | head -n1 || echo missing)"
  say "apt" "$([ "$a" = 1 ] && echo present || echo missing)"
  d=$(have dpkg);       mark dpkg "$d";       say "dpkg" "$([ "$d" = 1 ] && echo present || echo missing)"

  py=$(have python);    mark python "$py";    say "python" "$([ "$py" = 1 ] && python --version 2>&1 || echo missing)"
  c=$(have curl);       mark curl "$c";       say "curl" "$([ "$c" = 1 ] && echo present || echo missing)"
  u=$(have unzip);      mark unzip "$u";      say "unzip" "$([ "$u" = 1 ] && echo present || echo missing)"

  q=0; qemu_present && q=1; mark qemu "$q"
  if [ "$(have qemu-system-aarch64-headless)" = 1 ]; then say "qemu" "qemu-system-aarch64-headless"
  elif [ "$(have qemu-system-aarch64)" = 1 ]; then say "qemu" "qemu-system-aarch64"
  elif [ "$q" = 1 ]; then say "qemu" "包已安装，命令不在 PATH"
  else say "qemu" "missing (必需)"; fi

  # 可选依赖只提示，不计入失败
  opt=""
  for pkg in clang binutils python-tk; do
    if pkg_is_installed "$pkg"; then opt="$opt $pkg=ok"; else opt="$opt $pkg=missing"; fi
  done
  say "optional" "$opt"

  if [ "$d" = 1 ] && dpkg --audit 2>/dev/null | grep -q '[^[:space:]]'; then
    echo "WARN: dpkg --audit 报告有损坏/半安装包；先跑 apt --fix-broken install -y" >&2
  fi

  for f in "aster-os-termux_${VER}_aarch64.deb" "aster-xing_${VER}_aarch64.deb"; do
    if [ -f "$SCRIPT_DIR/$f" ]; then say "local asset" "$f"; else say "local asset" "$f (缺失，将走网络/脚本目录)"; fi
  done
  if [ -x "$BIN_DIR/aster" ]; then say "aster" "$BIN_DIR/aster 已存在"; else say "aster" "未安装"; fi
  if [ -x "$BIN_DIR/xing" ]; then say "xing" "$BIN_DIR/xing 已存在"; else say "xing" "未安装"; fi

  echo "----"
  echo "必需项通过 $ok，缺失 $bad"
  [ "$bad" = 0 ] && echo "环境可以安装：sh $0 all" || echo "先补齐缺失项，再运行：sh $0 all"
  [ "$bad" = 0 ]
}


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

apt_fix_broken() {
  if command -v apt-get >/dev/null 2>&1; then
    apt-get -f install -y || true
  elif command -v apt >/dev/null 2>&1; then
    apt -f install -y || true
  fi
}

pkg_update() {
  [ "$PKG_SKIPPED" = "1" ] && return 0
  command -v pkg >/dev/null 2>&1 || return 0
  echo "[termux-install] pkg update"
  pkg update -y || echo "WARN: pkg update failed; continuing with existing package lists" >&2
}

ensure_qemu() {
  if qemu_present; then
    echo "[termux-install] QEMU already present; skip full/headless variant install"
    return 0
  fi
  if [ "$PKG_SKIPPED" = "1" ]; then
    echo "[termux-install] ASTER_SKIP_PKG=1; skip QEMU installation"
    return 0
  fi
  if ! command -v pkg >/dev/null 2>&1; then
    echo "ERROR: pkg not found; install qemu-system-aarch64 or qemu-system-aarch64-headless manually" >&2
    return 1
  fi

  pkg_update
  if pkg install -y qemu-system-aarch64-headless; then
    return 0
  fi
  echo "WARN: headless QEMU install failed; trying qemu-system-aarch64" >&2
  if pkg install -y qemu-system-aarch64; then
    return 0
  fi

  echo "WARN: QEMU install failed; trying apt --fix-broken and retry" >&2
  apt_fix_broken
  if pkg install -y qemu-system-aarch64-headless; then
    return 0
  fi
  pkg install -y qemu-system-aarch64
}

ensure_required() {
  missing=""
  for pkg in "$@"; do
    if pkg_is_installed "$pkg"; then
      echo "[termux-install] $pkg already installed"
    else
      missing="$missing $pkg"
    fi
  done

  if [ -z "$missing" ]; then
    echo "[termux-install] required packages are already present"
    return 0
  fi
  if [ "$PKG_SKIPPED" = "1" ]; then
    echo "[termux-install] ASTER_SKIP_PKG=1; skip required packages:$missing"
    return 0
  fi
  if ! command -v pkg >/dev/null 2>&1; then
    echo "ERROR: pkg not found; install required packages manually:$missing" >&2
    return 1
  fi

  pkg_update
  if pkg install -y $missing; then
    return 0
  fi

  echo "WARN: pkg install failed; trying apt --fix-broken install" >&2
  apt_fix_broken
  pkg install -y $missing
}

ensure_optional() {
  if [ "$PKG_SKIPPED" = "1" ]; then
    echo "[termux-install] ASTER_SKIP_PKG=1; skip optional packages"
    return 0
  fi
  if ! command -v pkg >/dev/null 2>&1; then
    echo "WARN: pkg not found; optional packages skipped: $*" >&2
    return 0
  fi

  pkg_update
  for pkg in "$@"; do
    if pkg_is_installed "$pkg"; then
      echo "[termux-install] optional $pkg already installed"
      continue
    fi
    if pkg install -y "$pkg"; then
      echo "[termux-install] optional $pkg installed"
    else
      echo "WARN: optional $pkg failed; CLI/ZIP installation can continue without it" >&2
      OPTIONAL_FAILED=1
    fi
  done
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

make_wrapper() {
  name="$1"
  target="$2"
  mkdir -p "$BIN_DIR"
  # deb postinst 可能已经创建同名符号链接；先删除，避免 cat 顺着链接覆盖真实启动脚本。
  rm -f "$BIN_DIR/$name"
  cat > "$BIN_DIR/$name" <<EOF
#!/data/data/com.termux/files/usr/bin/sh
exec "$target" "\$@"
EOF
  chmod 755 "$BIN_DIR/$name"
}

install_local_deb() {
  deb="$1"
  [ -f "$deb" ] || return 1
  echo "[termux-install] install local package: $deb"
  if command -v pkg >/dev/null 2>&1; then
    if pkg install -y "$deb"; then
      return 0
    fi
    echo "WARN: pkg install failed; trying apt --fix-broken install" >&2
    apt_fix_broken
    pkg install -y "$deb"
    return $?
  fi
  if command -v apt-get >/dev/null 2>&1; then
    apt-get install -y "$deb"
    return $?
  fi
  if command -v apt >/dev/null 2>&1; then
    apt install -y "$deb"
    return $?
  fi
  echo "ERROR: pkg/apt not found; cannot resolve local deb dependencies. Do not use dpkg -i --force-depends." >&2
  return 1
}

install_os() {
  echo "[termux-install] Aster OS Termux runtime -> $OS_DIR"
  local_deb="$SCRIPT_DIR/aster-os-termux_${VER}_aarch64.deb"
  if [ -f "$local_deb" ]; then
    if install_local_deb "$local_deb"; then
      make_wrapper aster-os "$OS_DIR/termux-run.sh"
      make_wrapper aster "$OS_DIR/termux-run.sh"
      echo "[termux-install] done. Run: aster-os or aster"
      echo "[termux-install] VNC: 127.0.0.1:5901; serial log: /sdcard/aster.log"
    else
      REQUIRED_FAILED=1
      FAILED_ITEMS="$FAILED_ITEMS aster-os-termux.deb"
    fi
    return 0
  fi

  if qemu_present; then
    echo "[termux-install] detected existing QEMU; skip the conflicting QEMU variant"
  fi
  ensure_qemu || { REQUIRED_FAILED=1; FAILED_ITEMS="$FAILED_ITEMS qemu"; }
  ensure_required python unzip || { REQUIRED_FAILED=1; FAILED_ITEMS="$FAILED_ITEMS python/unzip"; }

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
  make_wrapper aster-os "$OS_DIR/termux-run.sh"
  make_wrapper aster "$OS_DIR/termux-run.sh"
  echo "[termux-install] done. Run: aster-os or aster"
  echo "[termux-install] VNC: 127.0.0.1:5901; serial log: /sdcard/aster.log"
}

install_xing() {
  echo "[termux-install] Xingyu toolchain -> $XING_DIR"
  local_deb="$SCRIPT_DIR/aster-xing_${VER}_aarch64.deb"
  if [ -f "$local_deb" ]; then
    if install_local_deb "$local_deb"; then
      make_wrapper xing "$XING_DIR/xing"
      make_wrapper aster-xing "$XING_DIR/xing"
      echo "[termux-install] done. Run: xing run examples/hello.xn"
    else
      REQUIRED_FAILED=1
      FAILED_ITEMS="$FAILED_ITEMS aster-xing.deb"
    fi
    return 0
  fi

  ensure_required python || { REQUIRED_FAILED=1; FAILED_ITEMS="$FAILED_ITEMS python"; }
  # clang/binutils/python-tk are optional for the Python CLI; a repository conflict
  # must not block the core Xingyu toolchain installation.
  ensure_optional clang binutils python-tk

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
  make_wrapper xing "$XING_DIR/xing"
  make_wrapper aster-xing "$XING_DIR/xing"
  echo "[termux-install] done. Run: xing run examples/hello.xn"
  echo "[termux-install] Graphical editor needs python-tk; CLI works without it."
}

case "$MODE" in
  --check|check)
    # 必须放在函数定义之后执行：dash 会按执行顺序找函数
    run_check
    exit $?
    ;;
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

if [ "$REQUIRED_FAILED" = "1" ]; then
  echo "" >&2
  echo "ERROR: required dependencies or local deb installation failed:${FAILED_ITEMS:- unknown}" >&2
  echo "Do not use 'dpkg -i --force-depends'; it can leave a broken package database." >&2
  echo "Try these commands in order, then rerun the installer:" >&2
  echo "  pkg update" >&2
  echo "  pkg upgrade -y" >&2
  echo "  apt --fix-broken install -y" >&2
  echo "  pkg install -y python unzip qemu-system-aarch64-headless" >&2
  exit 1
fi

if [ "$PKG_SKIPPED" = "1" ]; then
  echo "[termux-install] complete with ASTER_SKIP_PKG=1; ensure python/unzip/QEMU are installed manually."
elif [ "$OPTIONAL_FAILED" = "1" ]; then
  echo "[termux-install] complete with optional package warnings; core CLI/runtime files were installed."
else
  echo "[termux-install] complete. PREFIX=$PREFIX"
fi
echo "[termux-install] 自检：sh $0 --check；启动：aster 或 aster-os"

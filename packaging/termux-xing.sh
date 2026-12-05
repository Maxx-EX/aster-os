#!/usr/bin/env sh
# Termux 星语入口：优先使用 python3，缺失时给出安装命令。
DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if ! command -v python3 >/dev/null 2>&1; then
  echo "Termux 缺少 python3，正在提示安装..."
  echo "请执行：pkg update && pkg install python"
  exit 127
fi
exec python3 "$DIR/xing.py" "$@"

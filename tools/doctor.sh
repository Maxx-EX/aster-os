#!/bin/sh
# 环境体检：编译、打包、发布各自缺什么，一眼看到。
# 用法： sh tools/doctor.sh
ok=0; bad=0
need() { # need <名字> <命令/路径> <装法>
  p=$(command -v "$2" 2>/dev/null || true)
  [ -n "$p" ] || { [ -x "$HOME/.cargo/bin/$2" ] && p="$HOME/.cargo/bin/$2"; }
  if [ -n "$p" ]; then
    printf '  [OK]   %-22s %s\n' "$1" "$p"; ok=$((ok+1))
  else
    printf '  [缺]   %-22s %s\n' "$1" "$3"; bad=$((bad+1))
  fi
}
echo "Aster 构建环境体检"
echo "-- 编译 --"
need "aarch64 gcc"      aarch64-linux-gnu-gcc      "sh tools/setup-env.sh"
need "aarch64 g++"      aarch64-linux-gnu-g++      "sh tools/setup-env.sh"
need "aarch64 objcopy"  aarch64-linux-gnu-objcopy  "sh tools/setup-env.sh"
need "cargo"            cargo                      "rustup 安装后重新登录"
need "rustc"            rustc                      "同上"
echo "-- 运行 --"
need "qemu-system-aarch64" qemu-system-aarch64     "sh tools/setup-env.sh"
need "mkfs.vfat"        mkfs.vfat                  "sh tools/setup-env.sh"
need "mcopy"            mcopy                      "sh tools/setup-env.sh"
echo "-- 打包/发布 --"
need "openssl"          openssl                    "sh tools/setup-env.sh"
need "python3"          python3                    "sh tools/setup-env.sh"
if python3 -c "import PIL" >/dev/null 2>&1; then
  printf '  [OK]   %-22s %s\n' "python3-pil" "import PIL 正常"; ok=$((ok+1))
else
  printf '  [缺]   %-22s %s\n' "python3-pil" "pip install pillow（截图转换用）"; bad=$((bad+1))
fi
need "git"              git                        "sh tools/setup-env.sh"
need "gh"               gh                         "sh tools/setup-env.sh（可选）"
need "curl"             curl                       "sh tools/setup-env.sh"
need "xz"               xz                         "sh tools/setup-env.sh"
need "zip"              zip                        "sh tools/setup-env.sh"
echo
echo "结果：$ok 项就绪，$bad 项缺失"
[ "$bad" -eq 0 ] || exit 1

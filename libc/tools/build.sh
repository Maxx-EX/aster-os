#!/bin/sh
# AsterLibc 独立构建：把 libc 源码 + 一个 C 程序链接成 Aster 用户 ELF
# 用法： sh tools/build.sh <app.c> <out.elf> [CROSS 前缀]
set -e
APP=${1:?用法: sh tools/build.sh app.c out.elf}
OUT=${2:?用法: sh tools/build.sh app.c out.elf}
CROSS=${3:-aarch64-linux-gnu-}
HERE=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

for f in "$HERE"/src/*.c; do
    "$CROSS"gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
        -Wall -Wextra -I"$HERE"/include "$f" -o "$TMP/$(basename "$f" .c).o"
done
"$CROSS"gcc -c -mgeneral-regs-only -ffreestanding -nostdlib \
    "$HERE"/src/start.S -o "$TMP/start.o"
"$CROSS"ar rcs "$TMP/libasterlibc.a" "$TMP"/malloc.o "$TMP"/printf.o \
    "$TMP"/string.o "$TMP"/pthread.o

"$CROSS"gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
    -Wall -Wextra -I"$HERE"/include "$APP" -o "$TMP/app.o"
"$CROSS"ld -T "$HERE"/aster_user.ld -z max-page-size=0x1000 \
    -o "$OUT" "$TMP/app.o" "$TMP/start.o" "$TMP/libasterlibc.a"

"$CROSS"size "$OUT"

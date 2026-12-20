#!/usr/bin/env python3
"""Aster 引导器（Aster Boot）单独刷写 / 更新工具。

引导器不再塞进 ISO 或数据盘：它是 FAT 启动分区里的一个独立文件
`aster-boot.bin`，内核在 AsterFS 分区里按 kernel.0..n 由它加载。
所以只要换这一个文件，就能升级引导器，数据和用户文件都不动。

用法：
  # 看看镜像里现在装的是哪版引导器
  python3 tools/flash_boot.py --list --image build/aster-sdcard.img

  # 只把新引导器写进 SD 镜像的启动分区
  python3 tools/flash_boot.py --image build/aster-sdcard.img \
      --boot dist/boot/aster-boot-rpi3.bin

  # 直接写真实 SD 卡（挂载后的启动分区，或整盘镜像文件）
  sudo python3 tools/flash_boot.py --device /dev/sdX1 --boot aster-boot.bin --yes

  # 从整盘设备里把引导器抠出来做备份
  python3 tools/flash_boot.py --device /dev/sdX1 --dump boot-old.bin
"""
import argparse
import hashlib
import os
import shutil
import subprocess
import sys

NAME = "aster-boot.bin"


def need(tool):
    if not shutil.which(tool):
        sys.exit(f"[BOOT] 缺 {tool}（mtools 包里的命令）")


def run(*args, check=True):
    return subprocess.run(args, check=check, capture_output=True, text=True)


def mdir(target):
    r = run("mdir", "-i", target, "::", check=False)
    return r.stdout + r.stderr


def list_boot(target):
    out = mdir(target)
    for line in out.splitlines():
        if NAME in line:
            print("[BOOT]", line.strip())
            return True
    print(f"[BOOT] 启动分区里没有 {NAME}")
    return False


def dump_boot(target, out_path):
    if os.path.exists(out_path):
        os.unlink(out_path)
    run("mcopy", "-i", target, f"::{NAME}", out_path)
    h = hashlib.sha256(open(out_path, "rb").read()).hexdigest()
    print(f"[BOOT] 已导出 {out_path}  {os.path.getsize(out_path)} B")
    print(f"[BOOT] SHA-256 {h}")
    return h


def write_boot(target, src, yes=False):
    if not os.path.isfile(src):
        sys.exit(f"[BOOT] 找不到 {src}")
    data = open(src, "rb").read()
    h = hashlib.sha256(data).hexdigest()
    print(f"[BOOT] 源文件 {src}  {len(data)} B  sha256={h[:16]}…")
    if not yes:
        a = input(f"[BOOT] 把 {NAME} 写进 {target}？[y/N] ").strip().lower()
        if a not in ("y", "yes"):
            sys.exit("[BOOT] 已取消")
    # 先删再拷，避免旧文件残留尾巴
    run("mdel", "-i", target, f"::{NAME}", check=False)
    run("mcopy", "-i", target, src, f"::{NAME}")
    got = os.path.join("/tmp", "aster-boot-verify.bin")
    if os.path.exists(got):
        os.unlink(got)
    run("mcopy", "-i", target, f"::{NAME}", got)
    h2 = hashlib.sha256(open(got, "rb").read()).hexdigest()
    os.unlink(got)
    if h2 != h:
        sys.exit(f"[BOOT] 校验失败：写入后哈希 {h2[:16]}… != {h[:16]}…")
    print(f"[BOOT] 写入并校验通过（{NAME}）")


def check_config(target):
    r = run("mtype", "-i", target, "::config.txt", check=False)
    txt = r.stdout
    ok = "kernel=" + NAME in txt
    print("[BOOT] config.txt:", "kernel=" + NAME if ok else "没有指向 " + NAME)
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--image", help="SD 整盘镜像（MBR + FAT32 启动分区）")
    ap.add_argument("--device", help="真实 SD 卡的启动分区或整盘镜像文件")
    ap.add_argument("--boot", help="要写入的引导器文件")
    ap.add_argument("--dump", help="把当前引导器导出到这个路径")
    ap.add_argument("--list", action="store_true", help="只列出启动分区里的引导器")
    ap.add_argument("--yes", action="store_true", help="跳过确认")
    a = ap.parse_args()
    need("mcopy")

    target = a.device or a.image
    if not target:
        ap.print_help()
        sys.exit(1)
    if a.image and not os.path.isfile(a.image):
        sys.exit(f"[BOOT] 没有这个镜像：{a.image}")
    # mtools 认镜像文件时要加 :: 前缀分区偏移，这里只处理“启动分区”视角：
    # 对整盘镜像用 mcopy -i img@@偏移 的写法由调用方给分区偏移（默认 2048 扇区）
    if a.image and os.path.isfile(a.image) and not a.device:
        target = f"{a.image}@@{2048 * 512}"
        print(f"[BOOT] 按 2048 扇区偏移定位 FAT 启动分区：{target}")

    if a.list:
        list_boot(target)
        check_config(target)
        return
    if a.dump:
        dump_boot(target, a.dump)
        return
    if a.boot:
        write_boot(target, a.boot, a.yes)
        check_config(target)
        return
    list_boot(target)


if __name__ == "__main__":
    main()

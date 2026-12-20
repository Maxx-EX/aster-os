#!/usr/bin/env python3
"""把 build/kernel8.img 打成可直接 dd 到树莓派 SD 卡的双分区镜像。

布局（MBR，LBA 均以 512B 扇区为单位）：

    sector 0          MBR：p1 FAT32 启动区，p2 AsterFS 数据区
    sector 2048       p1 ASTERBOOT（64 MiB，FAT32）
                      aster-boot.bin / config.txt / 固件（引导器是独立文件，可单独更新）
    sector 133120      p2 ASTERFS（剩余空间，type 0x83）
                      从 build/aster.img 的 LBA2 起抽取 AFS 分区载荷

为什么 p2 不直接整盘 dd aster.img：aster.img 前两个扇区是 AsterDisk 头和
分区表，而 SD 卡整盘 sector0 已经是 MBR；内核在 MBR 模式下把 p2 起点作为
AsterFS 基址，所以 p2 的 LBA0 必须就是 AFS 超级块。
"""
import os
import shutil
import struct
import subprocess
import sys

SECTOR = 512
BOOT_START = 2048
BOOT_MB = 64
BOOT_SECTORS = BOOT_MB * 1024 * 1024 // SECTOR
DATA_START = BOOT_START + BOOT_SECTORS
CONFIG = """# Aster 星芒 —— 树莓派启动参数
arm_64bit=1
kernel=aster-boot.bin
enable_uart=1
dtoverlay=disable-bt
disable_overscan=1
gpu_mem=64
"""


def sh(*args):
    subprocess.run(args, check=True)


def mbr(boot_sectors: int, data_sectors: int) -> bytes:
    code = bytearray(446)
    table = bytearray(64)

    def entry(i, status, typ, start, sectors):
        e = struct.pack("<B3sB3sII", status, b"\x00\x00\x00", typ,
                        b"\xfe\xff\xff", start, sectors)
        table[i * 16:(i + 1) * 16] = e

    entry(0, 0x80, 0x0C, BOOT_START, boot_sectors)   # FAT32 LBA
    entry(1, 0x00, 0x83, DATA_START, data_sectors)   # AsterFS 数据分区
    return bytes(code) + bytes(table) + b"\x55\xaa"


def copy_file(src, dst, skip=0, dst_skip=0):
    with open(src, "rb") as f, open(dst, "r+b") as o:
        if skip:
            f.seek(skip * SECTOR)
        if dst_skip:
            o.seek(dst_skip * SECTOR)
        shutil.copyfileobj(f, o, length=1024 * 1024)


def main() -> int:
    if len(sys.argv) < 3:
        print("用法: python3 tools/mksdcard.py <kernel8.img> <out.img> [size_mb] [fw_dir] [afs.img]")
        return 2
    kern, out = sys.argv[1], sys.argv[2]
    size_mb = int(sys.argv[3]) if len(sys.argv) > 3 else 1024
    fw = sys.argv[4] if len(sys.argv) > 4 else None
    afs = sys.argv[5] if len(sys.argv) > 5 else "build/aster.img"
    if not os.path.exists(kern):
        print(f"找不到 {kern}（先 make rpi3）")
        return 1
    if size_mb < BOOT_MB + 16:
        print(f"镜像至少 {BOOT_MB + 16} MiB")
        return 1

    total_sectors = size_mb * 1024 * 1024 // SECTOR
    data_sectors = total_sectors - DATA_START
    if data_sectors <= 0:
        print("数据分区空间不足")
        return 1

    boot_img = out + ".boot"
    open(boot_img, "wb").truncate(BOOT_MB * 1024 * 1024)
    sh("mkfs.vfat", "-F", "32", "-n", "ASTERBOOT", boot_img)
    with open(out + ".cfg", "w") as f:
        f.write(CONFIG)
    sh("mcopy", "-i", boot_img, kern, "::aster-boot.bin")
    sh("mcopy", "-i", boot_img, out + ".cfg", "::config.txt")

    extra = 0
    if fw and os.path.isdir(fw):
        for name in ("bootcode.bin", "start.elf", "fixup.dat"):
            p = os.path.join(fw, name)
            if os.path.exists(p):
                sh("mcopy", "-i", boot_img, p, "::" + name)
                extra += 1
    flash_tool = os.path.join(os.path.dirname(os.path.abspath(__file__)), "flash_pi.py")
    if os.path.exists(flash_tool):
        sh("mcopy", "-i", boot_img, flash_tool, "::flash_pi.py")
    readme = out + ".txt"
    with open(readme, "w") as f:
        f.write("Aster OS Raspberry Pi SD image\n"
                "p1 ASTERBOOT FAT32: aster-boot.bin/config.txt/firmware\n"
                "p2 AsterFS: user applications and data\n"
                "Host flashing: python3 flash_pi.py --gui\n")
    sh("mcopy", "-i", boot_img, readme, "::README.TXT")

    with open(out, "wb") as f:
        f.truncate(size_mb * 1024 * 1024)
    with open(out, "r+b") as f:
        f.seek(0)
        f.write(mbr(BOOT_SECTORS, data_sectors))
        f.seek(BOOT_START * SECTOR)
        with open(boot_img, "rb") as p:
            shutil.copyfileobj(p, f, length=1024 * 1024)
        if afs and os.path.exists(afs):
            afs_sectors = os.path.getsize(afs) // SECTOR
            if afs_sectors - 2 > data_sectors:
                print(f"AFS 镜像太大：需要 {afs_sectors - 2} 扇区，p2 只有 {data_sectors}")
                return 1
            f.seek(DATA_START * SECTOR)
            copy_file(afs, out, skip=2, dst_skip=DATA_START)
            print(f"[SDCARD] AsterFS 已写入 p2 @ sector {DATA_START}（源 {afs}，跳过 ADSK 头 2 扇区）")
        else:
            print("[SDCARD] 未提供 AFS 镜像，p2 为空（内核可识别分区，但没有文件系统）")

    for tmp in (boot_img, out + ".cfg", readme):
        try: os.remove(tmp)
        except OSError: pass

    st = os.stat(out)
    print(f"[SDCARD] {out}  {st.st_size // (1024*1024)} MiB")
    print(f"[SDCARD] p1 FAT32 @ {BOOT_START}  {BOOT_MB} MiB；p2 AsterFS @ {DATA_START}  {data_sectors*512//1024//1024} MiB")
    print(f"[SDCARD] 固件 {extra} 个；一键刷入：python3 tools/flash_pi.py --gui")
    return 0


if __name__ == "__main__":
    sys.exit(main())

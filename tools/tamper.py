#!/usr/bin/env python3
"""把 AsterFS 里 kernel.0 的某个数据字节翻掉，用来验证引导器会拒绝未签名内核。"""
import struct
import sys

B = 4096
SECTOR = 512

def main(path):
    with open(path, "rb") as fh:
        raw = bytearray(fh.read())
    part_lba = struct.unpack_from("<Q", raw, SECTOR + 16)[0]     # 分区表第一项 start
    inode_off = part_lba * SECTOR + 3 * B + 1 * 64               # inode 表块 3，inode 1
    blk0 = struct.unpack_from("<I", raw, inode_off + 16)[0]      # blocks[0]
    data = part_lba * SECTOR + blk0 * B
    raw[data + 100] ^= 0xFF
    with open(path, "wb") as fh:
        fh.write(raw)
    print("[TAMPER] kernel.0 数据块 %d 第 100 字节已破坏" % blk0)

if __name__ == "__main__":
    main(sys.argv[1])

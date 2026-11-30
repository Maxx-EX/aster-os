#!/usr/bin/env python3
"""Aster 应用打包器（P5-6 app SDK）

把一个 EL0 ELF（用 C 或 Rust 写都行）打成 `.asp` 应用包，塞进 AFS 之后
`apps` 能列出来、`launch xxx.asp` 能直接跑。

包格式（定长 32 字节头 + ELF 原样）：
  0..4    "ASPA"
  4..8    版本 u32 = 1
  8..12   ELF 偏移 u32（= 32）
  12..16  ELF 长度 u32
  16..32  显示名（UTF-8，最多 15 字节 + NUL）
"""
import struct, sys, os

def build(elf_path, title, out_path):
    elf = open(elf_path, 'rb').read()
    if elf[:4] != b'\x7fELF':
        raise SystemExit('不是 ELF：%s' % elf_path)
    t = title.encode('utf-8')[:15]
    hdr = b'ASPA' + struct.pack('<III', 1, 32, len(elf)) + t.ljust(16, b'\x00')
    with open(out_path, 'wb') as f:
        f.write(hdr + elf)
    print('[APP] %s  ←  %s  (%d 字节, 标题 %s)' % (out_path, os.path.basename(elf_path), len(hdr) + len(elf), title))

if __name__ == '__main__':
    if len(sys.argv) < 4:
        print(__doc__)
        raise SystemExit(2)
    build(sys.argv[1], sys.argv[2], sys.argv[3])

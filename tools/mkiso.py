#!/usr/bin/env python3
"""把暂存目录打成 ISO9660 + Rock Ridge + Joliet。

不依赖 xorriso/genisoimage；云主机和 macOS/Linux 都能直接跑。
用法: python3 tools/mkiso.py <输出.iso> <暂存目录> [卷标]
"""
import os
import re
import sys

import pycdlib


def iso_path(rel: str, is_file: bool) -> str:
    # ISO9660 基础字符集比 Rock Ridge/Joliet 严格；原始文件名通过 rr_name/joliet_path 保留。
    safe = re.sub(r"[^A-Z0-9_]", "_", rel.upper())
    if is_file:
        safe += ";1"
    return "/" + safe


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    out, root = sys.argv[1], sys.argv[2]
    volume = (sys.argv[3] if len(sys.argv) > 3 else "ASTEROS").upper()[:32]
    root = os.path.abspath(root)
    if not os.path.isdir(root):
        print(f"暂存目录不存在: {root}", file=sys.stderr)
        return 2

    iso = pycdlib.PyCdlib()
    iso.new(interchange_level=3, vol_ident=volume, rock_ridge="1.09", joliet=3)

    dirs = []
    files = []
    for cur, dirnames, filenames in os.walk(root):
        dirnames.sort()
        filenames.sort()
        rel_dir = os.path.relpath(cur, root)
        if rel_dir != ".":
            dirs.append(rel_dir)
        for name in filenames:
            rel = os.path.normpath(os.path.join(rel_dir, name))
            if rel == ".":
                continue
            files.append(rel)

    for rel in sorted(dirs):
        base = os.path.basename(rel)
        iso.add_directory(
            iso_path=iso_path(rel, False),
            rr_name=base,
            joliet_path="/" + rel.replace(os.sep, "/"),
        )

    for rel in sorted(files):
        local = os.path.join(root, rel)
        iso.add_file(
            local,
            iso_path=iso_path(rel, True),
            rr_name=os.path.basename(rel),
            joliet_path="/" + rel.replace(os.sep, "/"),
        )

    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    iso.write(out)
    iso.close()
    print(f"[ISO] {out} {os.path.getsize(out)} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

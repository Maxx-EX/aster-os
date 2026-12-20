#!/usr/bin/env python3
"""把构建机系统信任库（/etc/ssl/certs/ca-certificates.crt）转成内核的根证书包。

输出：
  kernel/src/roots.bin   所有根证书 DER 顺序拼接
  kernel/src/roots.rs    offsets + roots() 迭代器

信任根跟随构建机的系统证书库：在干净机器上就是 Mozilla 公共根集合；
在带企业代理的机器上也会带上代理自己的根（这正是构建环境该有的行为）。
"""
import base64
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = "/etc/ssl/certs/ca-certificates.crt"
DST_BIN = os.path.join(ROOT, "kernel/src/roots.bin")
DST_RS = os.path.join(ROOT, "kernel/src/roots.rs")


def pem_blocks(path):
    txt = open(path, "r", errors="ignore").read()
    for m in re.finditer(
        r"-----BEGIN CERTIFICATE-----(.+?)-----END CERTIFICATE-----", txt, re.S
    ):
        body = re.sub(r"\s+", "", m.group(1))
        try:
            yield base64.b64decode(body)
        except Exception:
            continue


def der_len(b):
    # 只用来做一次基本合理性检查：SEQUENCE，长度不超过 8 KiB
    return len(b) > 64 and b[0] == 0x30 and len(b) < 8192


def main():
    src = sys.argv[1] if len(sys.argv) > 1 else SRC
    if not os.path.exists(src):
        print("[GENROOTS] 没有系统信任库，保留现有 roots.rs")
        return 0
    pack = bytearray()
    offs = []
    for der in pem_blocks(src):
        if not der_len(der):
            continue
        offs.append((len(pack), len(der)))
        pack += der
    if not offs:
        print("[GENROOTS] 解析不出证书，保留现有 roots.rs")
        return 0
    open(DST_BIN, "wb").write(bytes(pack))

    lines = [
        "// 由 tools/genroots.py 生成，别手改。",
        "// 来源：构建机的系统信任库（Mozilla 公共根 + 企业代理根）。",
        'static PACK: &[u8] = include_bytes!("roots.bin");',
        "",
        "static OFF: [(u32, u32); %d] = [" % len(offs),
    ]
    row = []
    for o, l in offs:
        row.append("(%d, %d)," % (o, l))
        if len(row) == 4:
            lines.append("    " + " ".join(row))
            row = []
    if row:
        lines.append("    " + " ".join(row))
    lines += [
        "];",
        "",
        "pub fn roots() -> impl Iterator<Item = &'static [u8]> {",
        "    OFF.iter().map(|&(o, l)| &PACK[o as usize..(o + l) as usize])",
        "}",
        "",
        "pub const COUNT: usize = %d;" % len(offs),
        "",
    ]
    open(DST_RS, "w").write("\n".join(lines))
    print("[GENROOTS] %d 张根证书，%d 字节 → kernel/src/roots.bin" % (len(offs), len(pack)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

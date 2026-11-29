#!/usr/bin/env python3
"""ASTER 刷机工具的算码部分：DL 锁解锁码 / 开发者测试激活码

和设备里 kernel/src/dl.rs 完全同一套算法（三层 HMAC 链），只是这边用 Python：

  DL 解锁码  = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3), "UNLOCK")[:8] → 16 hex
  测试激活码 k1 = SHA256("ASTER-DL-TEST-K1" ‖ EX3)
             k2 = SHA256("ASTER-DL-TEST-K2" ‖ EX3)
             k3 = SHA256("ASTER-DL-TEST-K3" ‖ EX3 ‖ id_le)
             code = HMAC(k3, HMAC(k2, HMAC(k1, id_le))) [:8] → 16 hex

EX3 默认从 build/manifest.txt 读；换机器/换构建就换文件，或用 --ex3 直接给 32 hex。
"""
import argparse
import hashlib
import hmac
import re
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def ex3_bytes(src: str | None) -> bytes:
    if src:
        h = re.sub(r"[^0-9A-Fa-f]", "", src)
        if len(h) != 64:
            raise SystemExit("EX3 要 32 字节（64 个十六进制字符）")
        return bytes.fromhex(h)
    text = (ROOT / "build" / "manifest.txt").read_text(encoding="utf-8")
    m = re.search(r"ex3=EX3-([0-9A-Fa-f]{16})-([0-9A-Fa-f]{16})", text)
    if not m:
        raise SystemExit("build/manifest.txt 里没有 ex3 行，先 make img 生成一次")
    return bytes.fromhex(m.group(1) + m.group(2))


def key_for(label: bytes, ex3: bytes) -> bytes:
    return hashlib.sha256(label + ex3).digest()


def unlock_code(ex3: bytes) -> str:
    k = key_for(b"ASTER-DL-UNLOCK-V1", ex3)
    return hmac.new(k, b"UNLOCK", hashlib.sha256).digest()[:8].hex().upper()


def dev_code(ex3: bytes, dev_id: int) -> str:
    k1 = key_for(b"ASTER-DL-TEST-K1", ex3)
    k2 = key_for(b"ASTER-DL-TEST-K2", ex3)
    nb = struct.pack("<I", dev_id)
    k3 = hashlib.sha256(b"ASTER-DL-TEST-K3" + ex3 + nb).digest()
    p1 = hmac.new(k1, nb, hashlib.sha256).digest()
    p2 = hmac.new(k2, p1, hashlib.sha256).digest()
    p3 = hmac.new(k3, p2, hashlib.sha256).digest()
    return p3[:8].hex().upper()


def main() -> None:
    ap = argparse.ArgumentParser(description="ASTER 刷机工具算码：DL 解锁 / 测试激活")
    ap.add_argument("what", choices=["unlock", "devcode", "both"])
    ap.add_argument("--ex3", help="32 字节 EX3（64 hex）；不给就从 build/manifest.txt 读")
    ap.add_argument("--id", type=int, help="测试模式 6 位编号（设备上 dev 命令显示的）")
    a = ap.parse_args()

    ex3 = ex3_bytes(a.ex3)
    if a.what in ("unlock", "both"):
        print(f"EX3     {ex3.hex().upper()}")
        print(f"解锁码  {unlock_code(ex3)}")
        print("用法    dl unlock " + unlock_code(ex3))
    if a.what in ("devcode", "both"):
        if not a.id:
            raise SystemExit("devcode 需要 --id <6 位编号>")
        c = dev_code(ex3, a.id)
        print(f"编号    {a.id:06d}")
        print(f"激活码  {c}")
        print(f"用法    dev {c}")


if __name__ == "__main__":
    main()

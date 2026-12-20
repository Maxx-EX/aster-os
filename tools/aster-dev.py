#!/usr/bin/env python3
"""ASTER 刷机工具（算码入口）—— v1.0.11 起改为调用签名工具

这里保留旧命令名，方便老脚本和老文档继续用，但**算法换成 RSA 签名**：
旧的 16 位解锁码 = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3), "UNLOCK")[:8]
已经删除（SEC-001）——EX3 是 `dl info`、`build/manifest.txt` 里公开的值，
谁拿到 EX3 都能算出同一串码，设备锁等于没锁。测试激活码的三层 HMAC 链同理（SEC-002）。

现在真正干活的在 tools/aster-unlock.py，私钥在 keys/dl-unlock.pem（不进仓库）：
  python3 tools/aster-dev.py unlock              → dl-unlock.sig（放进镜像根目录）
  python3 tools/aster-dev.py devcode --id 123456 → dl-test.sig
设备侧：`dl unlock` / `dev activate`（也支持直接粘 512 hex）。
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SIGNER = ROOT / "tools" / "aster-unlock.py"
MANIFEST = ROOT / "build" / "manifest.txt"


def ex3_from_manifest(manifest: Path) -> str:
    m = re.search(r"ex3=EX3-([0-9A-Fa-f]{16})-([0-9A-Fa-f]{16})", manifest.read_text(errors="ignore"))
    if not m:
        sys.exit(f"{manifest} 里没有 ex3 行，先 make image")
    return (m.group(1) + m.group(2)).upper()


def sign(kind: str, dev_id: int, ex3: str) -> None:
    out = ROOT / f"dl-{kind}.sig"
    cmd = [sys.executable, str(SIGNER)]
    if ex3:
        cmd += ["--ex3", ex3]
    cmd += [kind, "-o", str(out)]
    if kind == "test":
        cmd += ["--id", str(dev_id)]
    subprocess.run(cmd, check=True)
    print(f"\n放到镜像根目录后执行：{'dl unlock' if kind == 'unlock' else 'dev activate'}")
    print("或直接粘 hex：" + " ".join(f"{b:02x}" for b in out.read_bytes()))


def main() -> None:
    p = argparse.ArgumentParser(description="ASTER 算码（v1.0.11 起为签名授权）")
    p.add_argument("--ex3", default="", help="32 hex 的 EX3 公开段，默认读 build/manifest.txt")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("unlock")
    d = sub.add_parser("devcode")
    d.add_argument("--id", type=int, required=True)
    b = sub.add_parser("both")
    b.add_argument("--id", type=int, default=0)
    a = p.parse_args()

    ex3 = a.ex3.upper() or ex3_from_manifest(MANIFEST)
    if a.cmd in ("unlock", "both"):
        sign("unlock", 0, ex3)
    if a.cmd in ("devcode", "both"):
        sign("test", a.id, ex3)


if __name__ == "__main__":
    main()

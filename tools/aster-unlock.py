#!/usr/bin/env python3
"""ASTER 授权签名工具（v1.0.11 安全改造后替代 aster-dev.py 的算码功能）

为什么要换：旧方案解锁码 = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3), "UNLOCK")[:8]，
EX3 是 `dl info` 和 build/manifest.txt 里公开的值，任何人拿到 EX3 就能算出同一串码，
等于设备锁没有钥匙。现在改成 RSA-2048 签名：私钥只在开发机上，内核里只有公钥。

消息格式（和 kernel/src/dl.rs 完全一致）：
  DL 解锁   M = "ASTER-DL-UNLOCK-V2|" ‖ EX3公开段(32 hex)          → dl-unlock.sig
  测试激活  M = "ASTER-DL-TEST-V2|"   ‖ EX3公开段 ‖ "|" ‖ 编号十进制  → dl-test.sig
签名算法：RSA-2048 + PKCS#1 v1.5 + SHA-256，256 字节。
EX3 公开段 = manifest.txt 里 ex3=EX3-XXXXXXXXXXXXXXXX-XXXXXXXXXXXXXXXX 的第一段。

用法：
  python3 tools/aster-unlock.py keygen                 # 生成 keys/dl-unlock.pem（私钥，绝不提交）
  python3 tools/aster-unlock.py pubkey                 # 打印内核要用的 N 数组 + 指纹
  python3 tools/aster-unlock.py unlock                 # 出 dl-unlock.sig
  python3 tools/aster-unlock.py test --id 123456       # 出 dl-test.sig
  python3 tools/aster-unlock.py verify sig --kind unlock

设备侧：
  把 dl-unlock.sig 放到磁盘根目录 → 串口执行 dl unlock
  把 dl-test.sig  放到磁盘根目录 → dev new 取号后 dev activate
"""
import argparse
import hashlib
import re
import sys
from pathlib import Path

try:
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import padding, rsa
except ImportError:  # pragma: no cover
    sys.exit("需要 python3-cryptography：pip install cryptography")

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_KEY = ROOT / "keys" / "dl-unlock.pem"
MANIFEST = ROOT / "build" / "manifest.txt"

MSG_UNLOCK = b"ASTER-DL-UNLOCK-V2|"
MSG_TEST = b"ASTER-DL-TEST-V2|"


def ex3_public(manifest: Path) -> str:
    """manifest.txt 的 ex3=EX3-<32hex>-<32hex>，取前 16 字节（32 hex）"""
    txt = manifest.read_text(errors="ignore")
    m = re.search(r"ex3=EX3-([0-9A-Fa-f]{16})-([0-9A-Fa-f]{16})", txt)
    if not m:
        sys.exit(f"{manifest} 里没找到 ex3=EX3-XXXXXXXXXXXXXXXX-XXXXXXXXXXXXXXXX")
    # EX3_TAG 把前 16 字节（=32 hex）拆成两段显示，拼回去才是签名消息里的公开段
    return (m.group(1) + m.group(2)).upper()


def load_key(path: Path):
    if not path.exists():
        sys.exit(f"私钥不存在：{path}（先跑 keygen，或者把备份的 pem 放回去）")
    return serialization.load_pem_private_key(path.read_bytes(), None)


def message(kind: str, ex3: str, dev_id: int = 0) -> bytes:
    if kind == "unlock":
        return MSG_UNLOCK + ex3.encode()
    if kind == "test":
        return MSG_TEST + ex3.encode() + b"|" + str(dev_id).encode()
    sys.exit(f"未知类型 {kind}")


def sign(keypath: Path, kind: str, ex3: str, dev_id: int, out: Path, as_hex: bool) -> None:
    k = load_key(keypath)
    msg = message(kind, ex3, dev_id)
    sig = k.sign(msg, padding.PKCS1v15(), hashes.SHA256())
    if as_hex:
        out.write_text(" ".join(f"{b:02x}" for b in sig) + "\n")
    else:
        out.write_bytes(sig)
    fp = hashlib.sha256(k.public_key().public_numbers().n.to_bytes(256, "big")).hexdigest()[:16].upper()
    print(f"消息   {msg.decode()}")
    print(f"签名   {out}（{out.stat().st_size} 字节{' hex 文本' if as_hex else ''}）")
    print(f"公钥指纹 {fp}（要跟设备 dl info 打的一致，否则内核信的不是这把钥匙）")


def cmd_keygen(a) -> None:
    out = Path(a.out)
    if out.exists() and not a.force:
        sys.exit(f"{out} 已存在。换钥匙会让现有签名全部失效、还得重刷内核，确要换加 --force")
    k = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(
        k.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.PKCS8,
            serialization.NoEncryption(),
        )
    )
    out.chmod(0o600)
    fp = hashlib.sha256(k.public_key().public_numbers().n.to_bytes(256, "big")).hexdigest()[:16].upper()
    print(f"私钥   {out}（权限 600，keys/ 已在 .gitignore，别把它提交或塞进发行包）")
    print(f"指纹   {fp}")
    print("下一步 python3 tools/aster-unlock.py pubkey → 把 N 数组贴进 kernel/src/dlkey.rs")


def cmd_pubkey(a) -> None:
    k = load_key(Path(a.key))
    b = k.public_key().public_numbers().n.to_bytes(256, "big")
    fp = hashlib.sha256(b).hexdigest()[:16].upper()
    print(f"// 指纹 {fp}")
    print("pub const N: [u8; 256] = [")
    for i in range(0, 256, 12):
        print("    " + " ".join(f"0x{x:02x}," for x in b[i : i + 12]))
    print("];")


def cmd_verify(a) -> None:
    k = load_key(Path(a.key))
    ex3 = a.ex3.upper() if a.ex3 else ex3_public(Path(a.manifest))
    msg = message(a.kind, ex3, a.id)
    sig = Path(a.sig).read_bytes()
    if len(sig) != 256:
        sig = bytes.fromhex("".join(sig.decode(errors="ignore").split()))
    try:
        k.public_key().verify(sig, msg, padding.PKCS1v15(), hashes.SHA256())
        print(f"OK  {Path(a.sig).name} 对 {msg.decode()} 验签通过")
    except Exception:
        print(f"FAIL {Path(a.sig).name} 验签失败（消息或密钥不匹配）")
        sys.exit(1)


def main() -> None:
    p = argparse.ArgumentParser(description="ASTER 授权签名（DL 解锁 / 测试激活）")
    p.add_argument("--key", default=str(DEFAULT_KEY), help="私钥路径")
    p.add_argument("--manifest", default=str(MANIFEST), help="带 ex3 行的 manifest.txt")
    p.add_argument("--ex3", default="", help="直接给 32 hex 的 EX3 公开段")
    sub = p.add_subparsers(dest="cmd", required=True)

    kg = sub.add_parser("keygen", help="生成 RSA-2048 私钥")
    kg.add_argument("--out", default=str(DEFAULT_KEY))
    kg.add_argument("--force", action="store_true")
    kg.set_defaults(f=cmd_keygen)

    pk = sub.add_parser("pubkey", help="打印内核要嵌入的 N")
    pk.set_defaults(f=cmd_pubkey)

    for kind, name in (("unlock", "unlock"), ("test", "test")):
        s = sub.add_parser(name, help=f"生成 {kind} 签名")
        s.add_argument("--id", type=int, default=0, help="测试激活的 6 位编号")
        s.add_argument("-o", "--out", default=f"dl-{kind}.sig")
        s.add_argument("--hex", action="store_true", help="输出 512 hex 文本而不是二进制")
        s.set_defaults(f=sign, kind=kind)

    v = sub.add_parser("verify", help="本地验签")
    v.add_argument("sig")
    v.add_argument("--kind", choices=["unlock", "test"], default="unlock")
    v.add_argument("--id", type=int, default=0)
    v.set_defaults(f=cmd_verify)

    a = p.parse_args()
    if a.cmd in ("unlock", "test"):
        ex3 = a.ex3.upper() if a.ex3 else ex3_public(Path(a.manifest))
        sign(Path(a.key), a.cmd, ex3, a.id, Path(a.out), a.hex)
    else:
        a.f(a)


if __name__ == "__main__":
    main()

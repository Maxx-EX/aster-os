#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""星语工具链离线回归：词法目录、解释器、编译器检查、XUI 解析与生成。"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOLS = ROOT / "tools"
PY = sys.executable


def run(*args, check=True):
    p = subprocess.run([PY, *map(str, args)], cwd=ROOT, text=True, capture_output=True)
    if check and p.returncode != 0:
        raise AssertionError(f"命令失败: {' '.join(map(str, args))}\nSTDOUT:\n{p.stdout}\nSTDERR:\n{p.stderr}")
    return p


def main():
    # 1) 词法目录必须超过 400 个唯一符号。
    sys.path.insert(0, str(TOOLS))
    import xing_lexicon
    assert xing_lexicon.LEXICON_COUNT >= 400, xing_lexicon.LEXICON_COUNT
    assert len(xing_lexicon.LEXICON_BY_TOKEN) == xing_lexicon.LEXICON_COUNT
    print(f"PASS lexicon {xing_lexicon.LEXICON_COUNT} tokens")

    # 2) 统一入口与编译器 CLI。
    p = run(TOOLS / "xing.py", "version")
    assert "xing 1.0.6" in p.stdout
    p = run(TOOLS / "xingc.py", "--lexicon")
    assert "766 tokens" in p.stdout or int(p.stdout.split()[2]) >= 400
    print("PASS xing/xingc CLI")

    # 3) 解释器执行现有示例。
    p = run(TOOLS / "xingrun.py", ROOT / "examples" / "hello.xn")
    assert "fib(7) = 13" in p.stdout and "1+...+100 = 5050" in p.stdout
    p = run(TOOLS / "xingrun.py", ROOT / "examples" / "syntax.xn")
    for expected in ("and=8", "or=14", "xor=6", "shl=32", "shr=32", "not=-1", "tern=7", "do=10", "loop=3"):
        assert expected in p.stdout, expected
    p = run(TOOLS / "xingrun.py", ROOT / "examples" / "arrays.xn")
    assert "sum sq = 285" in p.stdout and "hit 49 at 7" in p.stdout and "fib7=13" in p.stdout
    print("PASS xingrun examples")

    # 4) 编译器只做检查，不依赖交叉工具链。
    for name in ("hello.xn", "syntax.xn", "arrays.xn"):
        run(TOOLS / "xingc.py", "--check", ROOT / "examples" / name)
    print("PASS xingc --check")

    # 5) XUI 解析和 C 生成。
    with tempfile.TemporaryDirectory(prefix="xing-test-") as td:
        for name in ("demo.xui", "layout.xui"):
            src = ROOT / "examples" / name
            run(TOOLS / "xui.py", src, "--check")
            out = Path(td) / (name.rsplit(".", 1)[0] + ".c")
            run(TOOLS / "xui.py", src, "-o", out)
            text = out.read_text(encoding="utf-8")
            assert "int main(void)" in text
            assert "AST_WIN_PRESENT" in text
    print("PASS xui parse/generate")

    # 6) 编辑器与统一入口可编译。
    run("-m", "py_compile", TOOLS / "xing_editor.py")
    run("-m", "py_compile", TOOLS / "xing.py")
    print("PASS editor/entry compile")

    print(f"XING TESTS PASS: {xing_lexicon.LEXICON_COUNT} lexicon tokens, 3 .xn, 2 .xui")
    return 0


if __name__ == "__main__":
    sys.exit(main())

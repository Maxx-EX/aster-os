#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""xing —— 星语跨平台统一入口。

子命令：
  run <file.xn> [-- args]   使用内置解释器直接运行（Windows/Linux/macOS/Termux）
  compile <file.xn> -o a.asp  使用 AArch64 交叉编译器生成 Aster 应用包
  check <file.xn>           只做语法检查
  ui <file.xui> -o out.c    编译星芒 UI 描述文件
  edit [file.xn]            打开跨平台星语编写器
  lexicon                   查看 400+ 词法目录统计
  version                   显示版本

示例：
  python3 tools/xing.py run examples/hello.xn
  python3 tools/xing.py compile examples/hello.xn -o build/hello.asp
  python3 tools/xing.py edit examples/hello.xn
"""

from __future__ import annotations

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import xingc  # noqa: E402
import xingrun  # noqa: E402
import xui  # noqa: E402
from xing_lexicon import LEXICON_COUNT, LEXICON_VERSION, by_family  # noqa: E402

HELP = __doc__


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if not argv or argv[0] in ("-h", "--help", "help"):
        print(HELP)
        return 0 if argv else 2

    cmd, rest = argv[0], argv[1:]
    if cmd in ("version", "-v", "--version"):
        print(f"xing {LEXICON_VERSION}")
        return 0
    if cmd in ("run", "r", "exec"):
        return xingrun.main(rest)
    if cmd in ("compile", "build", "c"):
        return xingc.main(rest)
    if cmd == "check":
        return xingc.main(["--check", *rest])
    if cmd == "lexicon":
        print(f"Xing Lexicon {LEXICON_VERSION}: {LEXICON_COUNT} tokens")
        for family, entries in by_family().items():
            print(f"  {family:9s} {len(entries):3d}")
        return 0
    if cmd in ("ui", "xui"):
        return xui.main(rest)
    if cmd in ("edit", "editor", "ide"):
        import xing_editor
        return xing_editor.main(rest)
    if cmd.endswith(".xn"):
        return xingrun.main(argv)
    if cmd.endswith(".xui"):
        return xui.main(argv)

    print(f"未知子命令：{cmd}\n")
    print(HELP)
    return 2


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""xingrun.py —— 星语跨平台解释器。

在 Windows / Linux / macOS / Termux 上用 Python 直接执行 .xn 源码，
不依赖 AArch64 交叉工具链。它与 xingc.py 共用词法和递归下降 Parser，
但走树遍历解释执行；Aster OS 内的原生发布仍由 xingc.py 编译成 .asp。

用法：
    python3 tools/xingrun.py examples/hello.xn
    python3 tools/xingrun.py app.xn -- arg1 arg2
    python3 tools/xingrun.py --check app.xn
"""

from __future__ import annotations

import math
import os
import platform
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from xingc import Parser, tokenize  # noqa: E402
from xing_lexicon import LEXICON_VERSION  # noqa: E402


class ReturnSignal(Exception):
    def __init__(self, value):
        self.value = value


class BreakSignal(Exception):
    pass


class ContinueSignal(Exception):
    pass


class Env:
    def __init__(self, parent=None):
        self.parent = parent
        self.values: dict[str, object] = {}

    def define(self, name, value):
        self.values[name] = value

    def get(self, name):
        if name in self.values:
            return self.values[name]
        if self.parent is not None:
            return self.parent.get(name)
        raise NameError(f"未定义变量 {name}")

    def set(self, name, value):
        if name in self.values:
            self.values[name] = value
            return
        if self.parent is not None:
            self.parent.set(name, value)
            return
        raise NameError(f"未定义变量 {name}，不能赋值")


def truthy(v):
    return v is not False and v != 0 and v != "" and v != [] and v != {}


def c_div(a, b):
    if b == 0:
        raise ZeroDivisionError("整数除以零")
    q = abs(a) // abs(b)
    return -q if (a < 0) != (b < 0) else q


def c_mod(a, b):
    if b == 0:
        raise ZeroDivisionError("整数取模零")
    q = c_div(a, b)
    return a - q * b


class Interpreter:
    def __init__(self, fns):
        self.fns = fns
        self.global_env = Env()
        self._install_builtins()

    def _install_builtins(self):
        g = self.global_env

        def b_print(*args):
            sys.stdout.write("".join(self._to_text(a) for a in args))
            return 0

        def b_println(*args):
            b_print(*args)
            sys.stdout.write("\n")
            return 0

        def b_len(v):
            return len(v)

        def b_abs(v):
            return abs(v)

        def b_min(*args):
            if len(args) == 1 and hasattr(args[0], "__iter__"):
                return min(args[0])
            return min(args)

        def b_max(*args):
            if len(args) == 1 and hasattr(args[0], "__iter__"):
                return max(args[0])
            return max(args)

        def b_sum(v):
            return sum(v)

        def b_int(v):
            if isinstance(v, str):
                return int(v.strip(), 0)
            return int(v)

        def b_str(v):
            return self._to_text(v)

        def b_bool(v):
            return 1 if truthy(v) else 0

        def b_float(v):
            return float(v)

        def b_range(*args):
            return list(range(*[int(a) for a in args]))

        def b_append(lst, value):
            lst.append(value)
            return lst

        def b_join(sep, items):
            return str(sep).join(self._to_text(x) for x in items)

        def b_split(s, sep=None):
            return str(s).split(sep)

        def b_upper(s):
            return str(s).upper()

        def b_lower(s):
            return str(s).lower()

        def b_replace(s, old, new):
            return str(s).replace(str(old), str(new))

        def b_trim(s):
            return str(s).strip()

        def b_starts(s, prefix):
            return 1 if str(s).startswith(str(prefix)) else 0

        def b_ends(s, suffix):
            return 1 if str(s).endswith(str(suffix)) else 0

        def b_find(s, sub):
            return str(s).find(str(sub))

        def b_substr(s, start, length=None):
            s = str(s)
            return s[start:] if length is None else s[start:start + length]

        def b_format(fmt, *args):
            return str(fmt).format(*args)

        def b_sqrt(v):
            return math.sqrt(float(v))

        def b_pow(a, b):
            return a ** b

        def b_floor(v):
            return math.floor(float(v))

        def b_ceil(v):
            return math.ceil(float(v))

        def b_round(v):
            return round(float(v))

        def b_clamp(v, lo, hi):
            return max(lo, min(hi, v))

        def b_type(v):
            return type(v).__name__

        def b_to_hex(v):
            return hex(int(v))

        def b_list(v):
            return list(v)

        def b_keys(d):
            return list(d.keys())

        def b_values(d):
            return list(d.values())

        def b_items(d):
            return list(d.items())

        def b_get(d, key, default=None):
            return d.get(key, default) if hasattr(d, "get") else default

        def b_read_file(path):
            with open(path, "r", encoding="utf-8") as f:
                return f.read()

        def b_write_file(path, content):
            with open(path, "w", encoding="utf-8") as f:
                f.write(str(content))
            return 1

        def b_exists(path):
            return 1 if os.path.exists(path) else 0

        def b_cwd():
            return os.getcwd()

        def b_platform():
            return platform.system()

        def b_arch():
            return platform.machine()

        def b_sleep(ms):
            time.sleep(max(0, int(ms)) / 1000.0)
            return 0

        def b_now():
            return int(time.time())

        def b_exit(code=0):
            raise SystemExit(int(code))

        for name, fn in {
            "print": b_print, "println": b_println, "len": b_len, "abs": b_abs,
            "min": b_min, "max": b_max, "sum": b_sum, "int": b_int, "str": b_str,
            "bool": b_bool, "float": b_float, "range": b_range, "append": b_append,
            "join": b_join, "split": b_split, "upper": b_upper, "lower": b_lower,
            "replace": b_replace, "trim": b_trim, "starts_with": b_starts,
            "ends_with": b_ends, "find": b_find, "substr": b_substr, "format": b_format,
            "sqrt": b_sqrt, "pow": b_pow, "floor": b_floor, "ceil": b_ceil,
            "round": b_round, "clamp": b_clamp, "type_of": b_type, "to_hex": b_to_hex,
            "list": b_list, "keys": b_keys, "values": b_values, "items": b_items,
            "get": b_get, "read_file": b_read_file, "write_file": b_write_file,
            "exists": b_exists, "cwd": b_cwd, "platform": b_platform, "arch": b_arch,
            "sleep": b_sleep, "now": b_now, "exit": b_exit,
        }.items():
            g.define(name, fn)

    @staticmethod
    def _to_text(v):
        if isinstance(v, bool):
            return "1" if v else "0"
        if isinstance(v, list):
            return "[" + ", ".join(Interpreter._to_text(x) for x in v) + "]"
        if isinstance(v, dict):
            return "{" + ", ".join(f"{k}: {Interpreter._to_text(v)}" for k, v in v.items()) + "}"
        return str(v)

    def run(self):
        if "main" not in self.fns:
            raise RuntimeError("星语程序必须有 fn main()")
        try:
            return self.call_fn("main", [])
        except ReturnSignal as r:
            return r.value

    def call_fn(self, name, args):
        if name not in self.fns:
            if name in self.global_env.values and callable(self.global_env.get(name)):
                return self.global_env.get(name)(*args)
            raise RuntimeError(f"未定义函数 {name}")
        params, body = self.fns[name]
        if len(args) != len(params):
            raise RuntimeError(f"函数 {name} 需要 {len(params)} 个参数，实际 {len(args)} 个")
        env = Env(self.global_env)
        for p, a in zip(params, args):
            env.define(p, a)
        try:
            self.exec_block(body, env)
        except ReturnSignal as r:
            return r.value
        return 0

    def exec_block(self, stmts, env):
        for st in stmts:
            self.exec_stmt(st, env)

    def exec_stmt(self, st, env):
        k = st[0]
        if k == "let":
            env.define(st[1], self.eval(st[2], env))
        elif k == "letarr":
            env.define(st[1], [0] * st[2])
        elif k == "assign":
            name, expr, op = st[1], st[2], st[3]
            if op == "=":
                env.set(name, self.eval(expr, env))
            else:
                old = env.get(name)
                rhs = self.eval(expr, env)
                env.set(name, self.apply_compound(op, old, rhs))
        elif k == "assignidx":
            name, idx, expr = st[1], st[2], st[3]
            arr = env.get(name)
            if not isinstance(arr, list):
                raise RuntimeError(f"{name} 不是数组")
            i = self.eval(idx, env)
            arr[i] = self.eval(expr, env)
        elif k == "print":
            for arg in st[1]:
                sys.stdout.write(self._to_text(self.eval(arg, env)))
        elif k == "if":
            if truthy(self.eval(st[1], env)):
                self.exec_block(st[2], env)
            elif st[3]:
                self.exec_block(st[3], env)
        elif k == "while":
            while truthy(self.eval(st[1], env)):
                try:
                    self.exec_block(st[2], env)
                except ContinueSignal:
                    continue
                except BreakSignal:
                    break
        elif k == "do":
            while True:
                try:
                    self.exec_block(st[1], env)
                except ContinueSignal:
                    pass
                except BreakSignal:
                    break
                if not truthy(self.eval(st[2], env)):
                    break
        elif k == "loop":
            while True:
                try:
                    self.exec_block(st[1], env)
                except ContinueSignal:
                    continue
                except BreakSignal:
                    break
        elif k == "for":
            _, init, cond, step, body = st
            if init is not None:
                self.exec_stmt(init, env)
            while cond is None or truthy(self.eval(cond, env)):
                try:
                    self.exec_block(body, env)
                except ContinueSignal:
                    pass
                except BreakSignal:
                    break
                if step is not None:
                    self.exec_stmt(step, env)
        elif k == "break":
            raise BreakSignal()
        elif k == "continue":
            raise ContinueSignal()
        elif k == "return":
            raise ReturnSignal(self.eval(st[1], env) if st[1] is not None else 0)
        elif k == "expr":
            self.eval(st[1], env)
        else:
            raise RuntimeError(f"解释器不支持语句 {k}")

    @staticmethod
    def apply_compound(op, old, rhs):
        if op == "+=": return old + rhs
        if op == "-=": return old - rhs
        if op == "*=": return old * rhs
        if op == "/=": return c_div(old, rhs)
        if op == "%=": return c_mod(old, rhs)
        if op == "&=": return old & rhs
        if op == "|=": return old | rhs
        if op == "^=": return old ^ rhs
        if op == "<<=": return old << rhs
        if op == ">>=": return old >> rhs
        raise RuntimeError(f"不支持复合赋值 {op}")

    def eval(self, e, env):
        k = e[0]
        if k == "num":
            return e[1]
        if k == "str":
            return e[1]
        if k == "var":
            return env.get(e[1])
        if k == "index":
            arr = env.get(e[1])
            return arr[self.eval(e[2], env)]
        if k == "call":
            name = e[1]
            args = [self.eval(a, env) for a in e[2]]
            return self.call_fn(name, args)
        if k == "cond":
            return self.eval(e[2], env) if truthy(self.eval(e[1], env)) else self.eval(e[3], env)
        if k == "un":
            v = self.eval(e[2], env)
            return -v if e[1] == "-" else ~v
        if k == "not":
            return 0 if truthy(self.eval(e[1], env)) else 1
        if k == "logand":
            left = self.eval(e[1], env)
            return left if not truthy(left) else self.eval(e[2], env)
        if k == "logor":
            left = self.eval(e[1], env)
            return left if truthy(left) else self.eval(e[2], env)
        if k == "bin":
            return self.eval_bin(e[1], self.eval(e[2], env), self.eval(e[3], env))
        raise RuntimeError(f"解释器不支持表达式 {k}")

    @staticmethod
    def eval_bin(op, a, b):
        if op == "+": return a + b
        if op == "-": return a - b
        if op == "*": return a * b
        if op == "/": return c_div(a, b)
        if op == "%": return c_mod(a, b)
        if op == "==": return 1 if a == b else 0
        if op == "!=": return 1 if a != b else 0
        if op == "<": return 1 if a < b else 0
        if op == "<=": return 1 if a <= b else 0
        if op == ">": return 1 if a > b else 0
        if op == ">=": return 1 if a >= b else 0
        if op == "&": return a & b
        if op == "|": return a | b
        if op == "^": return a ^ b
        if op == "<<": return a << b
        if op == ">>": return a >> b
        raise RuntimeError(f"不支持运算符 {op}")


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if argv in (["--version"], ["-V"]):
        print(f"xingrun {LEXICON_VERSION}")
        return 0
    check_only = False
    if argv and argv[0] == "--check":
        check_only = True
        argv = argv[1:]
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0 if argv else 2
    path = argv[0]
    try:
        with open(path, "r", encoding="utf-8") as f:
            src = f.read()
        program = Parser(tokenize(src)).program()
        if check_only:
            print(f"✓ {path} 解释器语法检查通过（{len(src.splitlines())} 行）")
            return 0
        result = Interpreter(program).run()
        if result not in (None, 0):
            return int(result)
        return 0
    except (SyntaxError, NameError, RuntimeError, ZeroDivisionError, IndexError, TypeError, ValueError) as e:
        print(f"星语运行错误：{e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""xingc.py —— 星语（Xing）编译器，.xn 源码 → Aster 原生 .asp 应用

    python3 tools/xingc.py app.xn -o build/app.asp        # 出应用包
    python3 tools/xingc.py app.xn -S -o build/app.s        # 只出汇编
    python3 tools/xingc.py app.xn --check                  # 只做语法/语义检查

星语是 Aster 自带的语言：编译成 AArch64 汇编，走系统同一套 CRT + 链接脚本，
产物就是能 launch 的 .asp —— 不是解释器外挂。

语法（v0.2）：
    let x = 1;                标量声明
    let a[8];                 数组声明（8 个 i64，下标 0..7）
    x = x + 1;  x += 2;       赋值 / 复合赋值（+= -= *= /=）
    a[i] = a[i] + 1;          数组读写
    if c { } else if c2 { } else { }
    while c { }
    for (i = 0; i < n; i += 1) { }
    break; continue;
    fn f(a, b) { return a + b; }   最多 4 参数，可递归
    print("hi", x, "\\n");     字符串原样打，整数十进制打
    return e;

运算符：+ - * / %  == != < <= > >=  && || !  一元 -，括号。
类型只有 i64；字符串只作为字面量（可放 print 和函数传参）。
"""
import argparse
import os
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from xing_lexicon import LEXICON_BY_TOKEN, LEXICON_COUNT, LEXICON_VERSION, by_family, markdown as lexicon_markdown

KEYWORDS = {"let", "fn", "return", "if", "else", "while", "for", "print",
            "break", "continue", "true", "false", "do", "loop"}

TEMP_SLOTS = 8


# ── 词法 ────────────────────────────────────────────────────────
class Tok:
    __slots__ = ("kind", "val", "line")

    def __init__(self, kind, val, line):
        self.kind = kind
        self.val = val
        self.line = line

    def __repr__(self):
        return f"{self.kind}:{self.val!r}@{self.line}"


def tokenize(src):
    toks = []
    i, n, line = 0, len(src), 1
    while i < n:
        c = src[i]
        if c in " \t\r":
            i += 1
            continue
        if c == "\n":
            line += 1
            i += 1
            continue
        if src.startswith("//", i) or c == "#":
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if c.isdigit():
            j = i
            while j < n and src[j].isdigit():
                j += 1
            toks.append(Tok("num", int(src[i:j]), line))
            i = j
            continue
        if c.isalpha() or c == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            w = src[i:j]
            # 原生解析器关键字保持 kw；核心语法目录中的扩展关键字也先标记为 kw。
            # 平台/UI/标准库词法不能抢占普通变量名，例如 c、row、value 仍按标识符处理。
            entry = LEXICON_BY_TOKEN.get(w)
            kind = "kw" if w in KEYWORDS or (entry is not None and entry["family"] == "core") else "id"
            toks.append(Tok(kind, w, line))
            i = j
            continue
        if c == '"':
            j = i + 1
            buf = []
            while j < n and src[j] != '"':
                if src[j] == "\\" and j + 1 < n:
                    e = src[j + 1]
                    buf.append({"n": "\n", "t": "\t", "r": "\r", '"': '"', "\\": "\\"}.get(e, e))
                    j += 2
                    continue
                if src[j] == "\n":
                    line += 1
                buf.append(src[j])
                j += 1
            if j >= n:
                raise SyntaxError(f"第 {line} 行：字符串没有收尾引号")
            toks.append(Tok("str", "".join(buf), line))
            i = j + 1
            continue
        two = src[i:i + 2]
        if two in ("==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "<<", ">>"):
            toks.append(Tok("op", two, line))
            i += 2
            continue
        if c in "+-*/%<>!=&|~^":
            toks.append(Tok("op", c, line))
            i += 1
            continue
        if c in "(){}[];,?:":
            toks.append(Tok("sym", c, line))
            i += 1
            continue
        raise SyntaxError(f"第 {line} 行：认不出的字符 {c!r}")
    toks.append(Tok("eof", "<eof>", line))
    return toks


# ── 语法 ────────────────────────────────────────────────────────
class Parser:
    def __init__(self, toks):
        self.t = toks
        self.p = 0

    def peek(self, k=0):
        return self.t[min(self.p + k, len(self.t) - 1)]

    def eat(self, kind=None, val=None):
        tk = self.peek()
        if kind and tk.kind != kind:
            raise SyntaxError(f"第 {tk.line} 行：这里要 {kind}，来了 {tk.kind}:{tk.val}")
        if val is not None and tk.val != val:
            raise SyntaxError(f"第 {tk.line} 行：这里要 {val!r}，来了 {tk.val!r}")
        self.p += 1
        return tk

    def end(self):
        """语句结尾：正常是 ';'；for 的 init/step 贴着 ')' 时可以省掉分号"""
        if self.peek().val == ";":
            self.eat()
        elif self.peek().val != ")":
            tk = self.peek()
            raise SyntaxError(f"第 {tk.line} 行：语句末尾缺 ';'（来了 {tk.val!r}）")

    def accept(self, val):
        if self.peek().val == val:
            self.p += 1
            return True
        return False

    def program(self):
        fns = {}
        while self.peek().kind != "eof":
            if self.peek().kind == "kw" and self.peek().val == "fn":
                name, params, body = self.fn()
                if name in fns:
                    raise SyntaxError(f"函数 {name} 定义了两次")
                fns[name] = (params, body)
            else:
                raise SyntaxError(f"第 {self.peek().line} 行：顶层只允许 fn")
        return fns

    def fn(self):
        self.eat("kw", "fn")
        name = self.eat("id").val
        self.eat("sym", "(")
        params = []
        if not self.accept(")"):
            while True:
                params.append(self.eat("id").val)
                if not self.accept(","):
                    break
            self.eat("sym", ")")
        if len(params) > 4:
            raise SyntaxError(f"{name} 参数超过 4 个（v0.2 上限）")
        return name, params, self.block()

    def block(self):
        self.eat("sym", "{")
        out = []
        while not self.accept("}"):
            out.append(self.stmt())
        return out

    def stmt(self):
        tk = self.peek()
        if tk.kind == "kw":
            if tk.val == "let":
                self.eat()
                name = self.eat("id").val
                if self.accept("["):
                    size = self.eat("num").val
                    if size <= 0 or size > 4096:
                        raise SyntaxError(f"数组 {name} 大小 {size} 不合理（1..4096）")
                    self.eat("sym", "]")
                    self.end()
                    return ("letarr", name, size)
                self.eat("op", "=")
                e = self.expr()
                self.end()
                return ("let", name, e)
            if tk.val == "if":
                self.eat()
                cond = self.expr()
                then = self.block()
                els = None
                if self.peek().kind == "kw" and self.peek().val == "else":
                    self.eat()
                    if self.peek().kind == "kw" and self.peek().val == "if":
                        els = [self.stmt()]
                    else:
                        els = self.block()
                return ("if", cond, then, els)
            if tk.val == "while":
                self.eat()
                cond = self.expr()
                return ("while", cond, self.block())
            if tk.val == "do":
                self.eat()
                body = self.block()
                self.eat("kw", "while")
                cond = self.expr()
                self.end()
                return ("do", body, cond)
            if tk.val == "loop":
                self.eat()
                return ("loop", self.block())
            if tk.val == "for":
                self.eat()
                self.eat("sym", "(")
                init = None if self.peek().val == ";" else self.stmt()
                if init is None:
                    self.end()
                cond = None if self.peek().val == ";" else self.expr()
                self.end()
                step = None if self.peek().val == ")" else self.stmt()
                self.eat("sym", ")")
                return ("for", init, cond, step, self.block())
            if tk.val == "break":
                self.eat()
                self.end()
                return ("break",)
            if tk.val == "continue":
                self.eat()
                self.end()
                return ("continue",)
            if tk.val == "return":
                self.eat()
                e = None
                if self.peek().val != ";":
                    e = self.expr()
                self.end()
                return ("return", e)
            if tk.val == "print":
                self.eat()
                self.eat("sym", "(")
                args = []
                if not self.accept(")"):
                    while True:
                        args.append(self.expr())
                        if not self.accept(","):
                            break
                    self.eat("sym", ")")
                self.end()
                return ("print", args)
        # 赋值：x = … / x += …  或  a[i] = …
        if tk.kind == "id" and self.peek(1).val in ("=", "+=", "-=", "*=", "/=", "<<", ">>"):
            name = self.eat().val
            op = self.eat("op").val
            e = self.expr()
            self.end()
            return ("assign", name, e, op)
        if tk.kind == "id" and self.peek(1).val == "[":
            save = self.p
            name = self.eat().val
            self.eat("sym", "[")
            idx = self.expr()
            self.eat("sym", "]")
            if self.peek().val == "=":
                self.eat()
                e = self.expr()
                self.end()
                return ("assignidx", name, idx, e)
            self.p = save  # 不是赋值，退回当表达式语句
        e = self.expr()
        self.end()
        return ("expr", e)

    def expr(self):
        e = self.logor()
        if self.accept("?"):
            a = self.expr()
            self.eat("sym", ":")
            b = self.expr()
            return ("cond", e, a, b)
        return e

    def logor(self):
        e = self.logand()
        while self.peek().val == "||":
            self.eat()
            e = ("logor", e, self.logand())
        return e

    def logand(self):
        e = self.bor()
        while self.peek().val == "&&":
            self.eat()
            e = ("logand", e, self.eq())
        return e

    def bor(self):
        e = self.bxor()
        while self.peek().val == "|":
            self.eat()
            e = ("bin", "|", e, self.bxor())
        return e

    def bxor(self):
        e = self.band()
        while self.peek().val == "^":
            self.eat()
            e = ("bin", "^", e, self.band())
        return e

    def band(self):
        e = self.eq()
        while self.peek().val == "&":
            self.eat()
            e = ("bin", "&", e, self.eq())
        return e

    def eq(self):
        e = self.cmp()
        while self.peek().val in ("==", "!="):
            op = self.eat().val
            e = ("bin", op, e, self.cmp())
        return e

    def cmp(self):
        e = self.add()
        while self.peek().val in ("<", "<=", ">", ">="):
            op = self.eat().val
            e = ("bin", op, e, self.add())
        return e

    def add(self):
        e = self.mul()
        while self.peek().val in ("+", "-"):
            op = self.eat().val
            e = ("bin", op, e, self.mul())
        return e

    def mul(self):
        e = self.shift()
        while self.peek().val in ("*", "/", "%"):
            op = self.eat().val
            e = ("bin", op, e, self.shift())
        return e

    def shift(self):
        e = self.unary()
        while self.peek().val in ("<<", ">>"):
            op = self.eat().val
            e = ("bin", op, e, self.unary())
        return e

    def unary(self):
        if self.peek().val == "-":
            self.eat()
            return ("un", "-", self.unary())
        if self.peek().val == "!":
            self.eat()
            return ("not", self.unary())
        if self.peek().val == "~":
            self.eat()
            return ("un", "~", self.unary())
        return self.primary()

    def primary(self):
        tk = self.peek()
        if tk.kind == "num":
            self.eat()
            return ("num", tk.val)
        if tk.kind == "str":
            self.eat()
            return ("str", tk.val)
        if tk.kind == "kw" and tk.val in ("true", "false"):
            self.eat()
            return ("num", 1 if tk.val == "true" else 0)
        if tk.kind == "id":
            name = self.eat().val
            if self.accept("("):
                args = []
                if not self.accept(")"):
                    while True:
                        args.append(self.expr())
                        if not self.accept(","):
                            break
                    self.eat("sym", ")")
                return ("call", name, args)
            if self.accept("["):
                idx = self.expr()
                self.eat("sym", "]")
                return ("index", name, idx)
            return ("var", name)
        if self.accept("("):
            e = self.expr()
            self.eat("sym", ")")
            return e
        raise SyntaxError(f"第 {tk.line} 行：表达式里不该出现 {tk.val!r}")


# ── 代码生成 ─────────────────────────────────────────────────────
RUNTIME = """
// —— 星语运行时（每次编译内联，不依赖外部库）——
xing_write:
    mov x8, #64
    mov x2, x1
    mov x1, x0
    mov x0, #1
    svc #0
    ret

xing_putint:
    stp x29, x30, [sp, #-16]!
    sub sp, sp, #64
    add x9, sp, #63
    mov x10, xzr
    mov x12, xzr
    mov x11, x0
    cmp x11, #0
    bge 1f
    neg x11, x11
    mov x12, #1
1:
    mov x13, #10
2:
    udiv x14, x11, x13
    msub x15, x14, x13, x11
    add x15, x15, #48
    sub x9, x9, #1
    strb w15, [x9]
    add x10, x10, #1
    mov x11, x14
    cbnz x11, 2b
    cbz x12, 4f
    sub x9, x9, #1
    mov x15, #45
    strb w15, [x9]
    add x10, x10, #1
4:
    mov x0, x9
    mov x1, x10
    bl xing_write
    add sp, sp, #64
    ldp x29, x30, [sp], #16
    ret
"""


class Codegen:
    def __init__(self, fns):
        self.fns = fns
        self.out = []
        self.strs = {}
        self.lbl = 0
        self.loops = []

    def new(self):
        self.lbl += 1
        return f".L{self.lbl}"

    def emit(self, s):
        self.out.append(s)

    def strlit(self, s):
        if s not in self.strs:
            self.strs[s] = f".LS{len(self.strs)}"
        return self.strs[s]

    def gen(self):
        self.emit(".text")
        for name, (params, body) in self.fns.items():
            self.gen_fn(name, params, body)
        self.emit(RUNTIME)
        self.emit(".section .rodata")
        for s, lab in self.strs.items():
            esc = s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")
            self.emit(f'{lab}: .asciz "{esc}"')
        if not self.strs:
            self.emit('.LS_empty: .asciz ""')
        return "\n".join(self.out) + "\n"

    # 槽位：标量 int，数组 (base, size)
    def walk_slots(self, sts, slots, fn):
        for st in sts:
            if st[0] == "let":
                if st[1] in slots:
                    raise SyntaxError(f"函数 {fn} 里变量 {st[1]} 重复声明")
                slots[st[1]] = len(slots)
            elif st[0] == "letarr":
                if st[1] in slots:
                    raise SyntaxError(f"函数 {fn} 里数组 {st[1]} 重复声明")
                base = len(slots)
                slots[st[1]] = (base, st[2])
                for _ in range(st[2]):
                    slots[f"__pad{base}_{_}"] = len(slots)
            elif st[0] == "if":
                self.walk_slots(st[2], slots, fn)
                if st[3]:
                    self.walk_slots(st[3], slots, fn)
            elif st[0] == "while":
                self.walk_slots(st[2], slots, fn)
            elif st[0] == "for":
                if st[1]:
                    self.walk_slots([st[1]], slots, fn)
                if st[3]:
                    self.walk_slots([st[3]], slots, fn)
                self.walk_slots(st[4], slots, fn)

    def slot_of(self, name):
        slots = self.cur[0]
        if name not in slots:
            raise SyntaxError(f"函数 {self.cur[2]} 里没有 {name}（先 let）")
        return slots[name]

    def gen_fn(self, name, params, body):
        slots = {}
        for p in params:
            slots[p] = len(slots)
        self.walk_slots(body, slots, name)
        frame = ((len(slots) * 8 + 15) // 16) * 16
        self.cur = (slots, frame, name)
        self.depth = 0
        self.loops = []
        self.emit(f".global {name}")
        self.emit(f"{name}:")
        self.emit("    stp x29, x30, [sp, #-16]!")
        self.emit("    mov x29, sp")
        self.emit(f"    sub sp, sp, #{frame + TEMP_SLOTS * 8}")
        for i, p in enumerate(params):
            self.emit(f"    str x{i}, {self.vaddr(slots[p])}")
        self.gen_block(body)
        self.emit("    mov x0, #0")
        self.emit(f"{name}_ret:")
        self.emit("    mov sp, x29")
        self.emit("    ldp x29, x30, [sp], #16")
        self.emit("    ret")

    def taddr(self, d):
        _, frame, _ = self.cur
        return f"[x29, #{-(16 + frame) - 8 * (d + 1)}]"

    def push(self, reg="x0"):
        if self.depth >= TEMP_SLOTS:
            raise SyntaxError("表达式太深（临时区 8 层）")
        self.emit(f"    str {reg}, {self.taddr(self.depth)}")
        self.depth += 1

    def pop(self, reg="x1"):
        self.depth -= 1
        self.emit(f"    ldr {reg}, {self.taddr(self.depth)}")

    def vaddr(self, i):
        _, frame, _ = self.cur
        return f"[x29, #{-(16 + frame) + i * 8}]"

    def abase(self, base):
        _, frame, _ = self.cur
        return 16 + frame - base * 8

    def gen_block(self, sts):
        for st in sts:
            self.gen_stmt(st)

    def gen_stmt(self, st):
        k = st[0]
        if k == "let":
            self.gen_expr(st[2])
            self.emit(f"    str x0, {self.vaddr(self.slot_of(st[1]))}")
        elif k == "letarr":
            self.slot_of(st[1])  # 只校验存在
        elif k == "assign":
            name, e, op = st[1], st[2], st[3]
            s = self.slot_of(name)
            if isinstance(s, tuple):
                raise SyntaxError(f"{name} 是数组，不能整体赋值")
            if op == "=":
                self.gen_expr(e)
                self.emit(f"    str x0, {self.vaddr(s)}")
            else:
                self.emit(f"    ldr x0, {self.vaddr(s)}")
                self.push()
                self.gen_expr(e)
                self.pop()
                self.emit(f"    {self.arith(op[0])} x0, x1, x0")
                self.emit(f"    str x0, {self.vaddr(s)}")
            return
        elif k == "assignidx":
            name, idx, e = st[1], st[2], st[3]
            s = self.slot_of(name)
            if not isinstance(s, tuple):
                raise SyntaxError(f"{name} 不是数组，不能 a[i]=…")
            self.gen_expr(e)
            self.push()
            self.gen_expr(idx)
            self.emit(f"    sub x9, x29, #{self.abase(s[0])}")
            self.emit("    add x9, x9, x0, lsl #3")
            self.pop()
            self.emit("    str x1, [x9]")
            return
        elif k == "print":
            for a in st[1]:
                if a[0] == "str":
                    lab = self.strlit(a[1])
                    self.emit(f"    adrp x0, {lab}\n    add x0, x0, :lo12:{lab}")
                    self.emit(f"    mov x1, #{len(a[1].encode('utf-8'))}")
                    self.emit("    bl xing_write")
                else:
                    self.gen_expr(a)
                    self.emit("    bl xing_putint")
        elif k == "if":
            lelse, lend = self.new(), self.new()
            self.gen_expr(st[1])
            self.emit(f"    cbz x0, {lelse}")
            self.gen_block(st[2])
            self.emit(f"    b {lend}")
            self.emit(f"{lelse}:")
            if st[3]:
                self.gen_block(st[3])
            self.emit(f"{lend}:")
        elif k == "while":
            ltop, lcont, lend = self.new(), self.new(), self.new()
            self.emit(f"{ltop}:")
            self.gen_expr(st[1])
            self.emit(f"    cbz x0, {lend}")
            self.loops.append((lend, lcont))
            self.gen_block(st[2])
            self.loops.pop()
            self.emit(f"{lcont}:")
            self.emit(f"    b {ltop}")
            self.emit(f"{lend}:")
        elif k == "do":
            body, cond = st[1], st[2]
            ltop, lcont, lend = self.new(), self.new(), self.new()
            self.emit(f"{ltop}:")
            self.loops.append((lend, lcont))
            self.gen_block(body)
            self.loops.pop()
            self.emit(f"{lcont}:")
            self.gen_expr(cond)
            self.emit(f"    cbnz x0, {ltop}")
            self.emit(f"{lend}:")
        elif k == "loop":
            ltop, lcont, lend = self.new(), self.new(), self.new()
            self.emit(f"{ltop}:")
            self.loops.append((lend, lcont))
            self.gen_block(st[1])
            self.loops.pop()
            self.emit(f"{lcont}:")
            self.emit(f"    b {ltop}")
            self.emit(f"{lend}:")
        elif k == "for":
            _, cond, step, body = st[1], st[2], st[3], st[4]
            if st[1]:
                self.gen_stmt(st[1])
            ltop, lcont, lend = self.new(), self.new(), self.new()
            self.emit(f"{ltop}:")
            if cond is not None:
                self.gen_expr(cond)
                self.emit(f"    cbz x0, {lend}")
            self.loops.append((lend, lcont))
            self.gen_block(body)
            self.loops.pop()
            self.emit(f"{lcont}:")
            if step is not None:
                self.gen_stmt(step)
            self.emit(f"    b {ltop}")
            self.emit(f"{lend}:")
        elif k == "break":
            if not self.loops:
                raise SyntaxError("break 不在循环里")
            self.emit(f"    b {self.loops[-1][0]}")
        elif k == "continue":
            if not self.loops:
                raise SyntaxError("continue 不在循环里")
            self.emit(f"    b {self.loops[-1][1]}")
        elif k == "return":
            if st[1] is not None:
                self.gen_expr(st[1])
            self.emit(f"    b {self.cur[2]}_ret")
        elif k == "expr":
            self.gen_expr(st[1])
        else:
            raise SyntaxError(f"没实现的语句 {k}")

    @staticmethod
    def arith(op):
        return {"+": "add", "-": "sub", "*": "mul"}[op]

    def gen_expr(self, e):
        k = e[0]
        if k == "num":
            v = e[1]
            if -4096 <= v <= 4095:
                self.emit(f"    mov x0, #{v}")
            else:
                v &= (1 << 64) - 1
                self.emit(f"    mov x0, #{v & 0xffff}")
                if v & ~0xffff:
                    self.emit(f"    movk x0, #{(v >> 16) & 0xffff}, lsl #16")
                if v & ~0xffffffff:
                    self.emit(f"    movk x0, #{(v >> 32) & 0xffff}, lsl #32")
                if v & ~0xffffffffffff:
                    self.emit(f"    movk x0, #{(v >> 48) & 0xffff}, lsl #48")
        elif k == "str":
            lab = self.strlit(e[1])
            self.emit(f"    adrp x0, {lab}\n    add x0, x0, :lo12:{lab}")
        elif k == "var":
            s = self.slot_of(e[1])
            if isinstance(s, tuple):
                raise SyntaxError(f"{e[1]} 是数组，不能当整数用")
            self.emit(f"    ldr x0, {self.vaddr(s)}")
        elif k == "index":
            s = self.slot_of(e[1])
            if not isinstance(s, tuple):
                raise SyntaxError(f"{e[1]} 不是数组，不能用 []")
            self.gen_expr(e[2])
            self.emit(f"    sub x9, x29, #{self.abase(s[0])}")
            self.emit("    add x9, x9, x0, lsl #3")
            self.emit("    ldr x0, [x9]")
        elif k == "cond":
            lelse, lend = self.new(), self.new()
            self.gen_expr(e[1])
            self.emit(f"    cbz x0, {lelse}")
            self.gen_expr(e[2])
            self.emit(f"    b {lend}")
            self.emit(f"{lelse}:")
            self.gen_expr(e[3])
            self.emit(f"{lend}:")
        elif k == "un":
            self.gen_expr(e[2])
            self.emit("    neg x0, x0" if e[1] == "-" else "    mvn x0, x0")
        elif k == "not":
            self.gen_expr(e[1])
            self.emit("    cmp x0, #0\n    cset x0, eq")
        elif k in ("logand", "logor"):
            lshort, lend = self.new(), self.new()
            self.gen_expr(e[1])
            # 短路：&& 左边假就跳 0；|| 左边真就跳 1
            self.emit(f"    {'cbz' if k == 'logand' else 'cbnz'} x0, {lshort}")
            self.gen_expr(e[2])
            self.emit(f"    {'cbz' if k == 'logand' else 'cbnz'} x0, {lshort}")
            self.emit("    mov x0, #1")
            self.emit(f"    b {lend}")
            self.emit(f"{lshort}:")
            self.emit(f"    mov x0, #{0 if k == 'logand' else 1}")
            self.emit(f"{lend}:")
        elif k == "bin":
            op = e[1]
            self.gen_expr(e[2])
            self.push()
            self.gen_expr(e[3])
            self.pop()
            if op == "+":
                self.emit("    add x0, x1, x0")
            elif op == "-":
                self.emit("    sub x0, x1, x0")
            elif op == "*":
                self.emit("    mul x0, x1, x0")
            elif op in ("/", "%"):
                self.emit("    sdiv x2, x1, x0")
                if op == "/":
                    self.emit("    mov x0, x2")
                else:
                    self.emit("    msub x0, x2, x0, x1")
            elif op == "==":
                self.emit("    cmp x1, x0\n    cset x0, eq")
            elif op == "!=":
                self.emit("    cmp x1, x0\n    cset x0, ne")
            elif op == "<":
                self.emit("    cmp x1, x0\n    cset x0, lt")
            elif op == "<=":
                self.emit("    cmp x1, x0\n    cset x0, le")
            elif op == ">":
                self.emit("    cmp x1, x0\n    cset x0, gt")
            elif op == ">=":
                self.emit("    cmp x1, x0\n    cset x0, ge")
            elif op == "&":
                self.emit("    and x0, x1, x0")
            elif op == "|":
                self.emit("    orr x0, x1, x0")
            elif op == "^":
                self.emit("    eor x0, x1, x0")
            elif op == "<<":
                self.emit("    lslv x0, x1, x0")
            elif op == ">>":
                self.emit("    asrv x0, x1, x0")
            else:
                raise SyntaxError(f"没实现的运算符 {op}")
        elif k == "call":
            name, args = e[1], e[2]
            if name not in self.fns:
                raise SyntaxError(f"没定义函数 {name}")
            base = self.depth
            for a in args:
                self.gen_expr(a)
                self.push()
            for i in range(len(args)):
                self.emit(f"    ldr x{i}, {self.taddr(base + i)}")
            self.depth = base
            self.emit(f"    bl {name}")
        else:
            raise SyntaxError(f"没实现的表达式 {k}")


TEMP_AREA = TEMP_SLOTS * 8


def find_sysroot(here: str) -> str:
    """找 CRT + libc + 链接脚本：装好的工具链用同目录 sysroot，仓库里用 build/libc"""
    cands = [
        os.environ.get("ASTER_ROOT", "") and os.path.join(os.environ["ASTER_ROOT"], "build", "libc"),
        os.path.join(here, "sysroot"),
        os.path.join(here, "..", "build", "libc"),
    ]
    for c in cands:
        if c and os.path.exists(os.path.join(c, "start.o")) and os.path.exists(os.path.join(c, "libasterlibc.a")):
            return os.path.abspath(c)
    raise SystemExit("找不到 CRT/libc：先在同仓库跑 make img，或把 start.o/libasterlibc.a/aster_user.ld 放进 sysroot/，或用 ASTER_ROOT 指仓库根")


def pack_asp(elf: bytes, title: str) -> bytes:
    """ASPA 应用包：32 字节头 + ELF 原样（和 pkgtool.py asp 同一格式）"""
    t = title.encode("utf-8")[:15]
    return b"ASPA" + struct.pack("<III", 1, 32, len(elf)) + t.ljust(16, b"\x00") + elf


def build_asm(src):
    fns = Parser(tokenize(src)).program()
    if "main" not in fns:
        raise SyntaxError("星语程序必须有 fn main()")
    return Codegen(fns).gen()


def main(argv=None):
    ap = argparse.ArgumentParser(description="星语编译器（.xn → .asp）")
    ap.add_argument("src", nargs="?", default=None)
    ap.add_argument("-o", "--out", default=None)
    ap.add_argument("-S", "--asm", action="store_true", help="只出 .s")
    ap.add_argument("--check", action="store_true", help="只做语法/语义检查")
    ap.add_argument("--title", default=None, help="应用标题（默认文件名）")
    ap.add_argument("--keep", action="store_true", help="保留中间 .s/.elf")
    ap.add_argument("--lexicon", action="store_true", help="输出词法目录统计")
    ap.add_argument("--lexicon-markdown", action="store_true", help="输出 Markdown 词法目录")
    ap.add_argument("--version", action="store_true", help="显示编译器版本")
    args = ap.parse_args(argv)

    if args.version:
        print(f"xingc {LEXICON_VERSION}")
        return 0
    if args.lexicon:
        print(f"Xing Lexicon {LEXICON_VERSION}: {LEXICON_COUNT} tokens")
        for family, entries in by_family().items():
            print(f"  {family:9s} {len(entries):3d}")
        return 0
    if args.lexicon_markdown:
        print(lexicon_markdown(), end="")
        return 0
    if not args.src:
        ap.error("缺少源文件；使用 --lexicon 可查看词法目录")

    root = os.environ.get("ASTER_ROOT") or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cross = os.environ.get("CROSS", "aarch64-linux-gnu-")
    if not cross.endswith("-"):
        cross += "-"
    src = open(args.src, encoding="utf-8").read()
    name = os.path.splitext(os.path.basename(args.src))[0]
    asm = build_asm(src)

    if args.check:
        print(f"✓ {args.src} 语法通过（{len(src.splitlines())} 行）")
        return 0
    out = args.out or os.path.join("build", name + ".asp")
    if args.asm:
        open(out, "w", encoding="utf-8").write(asm)
        print(f"→ {out}（汇编）")
        return 0

    tmp = tempfile.mkdtemp(prefix="xing-")
    spath = os.path.join(tmp, name + ".s")
    opath = os.path.join(tmp, name + ".o")
    epath = os.path.join(tmp, name + ".elf")
    open(spath, "w", encoding="utf-8").write(asm)
    subprocess.run([cross + "gcc", "-c", "-nostdlib", "-fno-stack-protector", spath, "-o", opath], check=True)
    here = os.path.dirname(os.path.abspath(__file__))
    sysroot = find_sysroot(here)
    lds = os.path.join(sysroot, "aster_user.ld")
    if not os.path.exists(lds):
        for c in (os.path.join(sysroot, "..", "..", "libc", "aster_user.ld"),
                  os.path.join(here, "..", "libc", "aster_user.ld")):
            if os.path.exists(c):
                lds = os.path.abspath(c)
                break
    ld = [cross + "ld", "-T", lds, "-z", "max-page-size=0x1000",
          "-o", epath,
          os.path.join(sysroot, "start.o"), opath,
          os.path.join(sysroot, "libasterlibc.a")]
    subprocess.run(ld, check=True)
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    elf = open(epath, "rb").read()
    open(out, "wb").write(pack_asp(elf, args.title or name))
    print(f"→ {out}（{len(elf) + 32} 字节 ASPA，标题「{args.title or name}」）")
    if args.keep:
        print(f"中间件：{spath} {epath}")
    print(f"→ {out}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SyntaxError as e:
        print(f"星语语法错误：{e}", file=sys.stderr)
        sys.exit(2)

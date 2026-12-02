#!/usr/bin/env python3
"""xingc.py —— 星语（Xing）编译器，.xn 源码 → Aster 原生 .asp 应用

    python3 tools/xingc.py app.xn -o build/app.asp          # 直接出应用包
    python3 tools/xingc.py app.xn -S -o build/app.s          # 只出汇编
    python3 tools/xingc.py app.xn -o build/app.asp --run      # 编完用 qemu 跑一下（可选）

星语是 Aster 自带的脚本级语言：语法小、语义硬，编译成 AArch64 汇编，
再走系统同一套 CRT + 链接脚本，产物就是能 launch 的 .asp —— 不是解释器外挂。

语法（v0.1）：
    let x = 1;                声明（函数内任意位置）
    x = x + 1;                赋值（变量必须先 let）
    if x < 3 { ... } else { ... }
    while x < 3 { ... }
    fn add(a, b) { return a + b; }
    print("hi", x, "\\n");     字符串原样打，整数按十进制打
    return 0;

类型只有 i64 和字符串字面量；运算符 + - * / % == != < <= > >= 与一元 -。
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

KEYWORDS = {"let", "fn", "return", "if", "else", "while", "print", "true", "false"}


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
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if c == "#":  # 行注释的另一种写法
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
            toks.append(Tok("kw" if w in KEYWORDS else "id", w, line))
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
        if two in ("==", "!=", "<=", ">="):
            toks.append(Tok("op", two, line))
            i += 2
            continue
        if c in "+-*/%<>=":
            toks.append(Tok("op", c, line))
            i += 1
            continue
        if c in "(){};,":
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
        body = self.block()
        return name, params, body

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
                self.eat("op", "=")
                e = self.expr()
                self.eat("sym", ";")
                return ("let", name, e)
            if tk.val == "if":
                self.eat()
                cond = self.expr()
                then = self.block()
                els = None
                if self.peek().kind == "kw" and self.peek().val == "else":
                    self.eat()
                    els = self.block()
                return ("if", cond, then, els)
            if tk.val == "while":
                self.eat()
                cond = self.expr()
                return ("while", cond, self.block())
            if tk.val == "return":
                self.eat()
                e = None
                if self.peek().val != ";":
                    e = self.expr()
                self.eat("sym", ";")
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
                self.eat("sym", ";")
                return ("print", args)
        if tk.kind == "id" and self.peek(1).val == "=":
            name = self.eat().val
            self.eat("op", "=")
            e = self.expr()
            self.eat("sym", ";")
            return ("assign", name, e)
        e = self.expr()
        self.eat("sym", ";")
        return ("expr", e)

    def expr(self):
        return self.eq()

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
        e = self.unary()
        while self.peek().val in ("*", "/", "%"):
            op = self.eat().val
            e = ("bin", op, e, self.unary())
        return e

    def unary(self):
        if self.peek().val == "-":
            self.eat()
            return ("un", "-", self.unary())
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
            return ("var", name)
        if self.accept("("):
            e = self.expr()
            self.eat("sym", ")")
            return e
        raise SyntaxError(f"第 {tk.line} 行：表达式里不该出现 {tk.val!r}")


# ── 代码生成 ─────────────────────────────────────────────────────
TEMP_SLOTS = 8
TEMP_AREA = TEMP_SLOTS * 8

RUNTIME = """
// —— 星语运行时（每次编译都内联进来，不依赖外部库）——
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
        return "\n".join(self.out) + "\n"

    def gen_fn(self, name, params, body):
        # 先收集本地变量：参数 + 所有 let（扁平作用域，够 v0.1 用）
        slots = {}
        for p in params:
            slots[p] = len(slots)
        def walk(sts):
            for st in sts:
                if st[0] == "let" and st[1] not in slots:
                    slots[st[1]] = len(slots)
                elif st[0] == "if":
                    walk(st[2])
                    if st[3]:
                        walk(st[3])
                elif st[0] == "while":
                    walk(st[2])
        walk(body)
        frame = ((len(slots) * 8 + 15) // 16) * 16
        self.depth = 0
        self.cur = (slots, frame, name)
        self.emit(f".global {name}")
        self.emit(f"{name}:")
        self.emit("    stp x29, x30, [sp, #-16]!")
        self.emit("    mov x29, sp")
        self.emit(f"    sub sp, sp, #{frame + TEMP_AREA}")
        for i, p in enumerate(params):
            if i < 4:
                self.emit(f"    str x{i}, {self.vaddr(slots[p])}")
        self.gen_block(body)
        self.emit("    mov x0, #0")
        self.emit(f"{name}_ret:")
        self.emit("    mov sp, x29")
        self.emit("    ldp x29, x30, [sp], #16")
        self.emit("    ret")

    def gen_block(self, sts):
        for st in sts:
            self.gen_stmt(st)

    def gen_stmt(self, st):
        k = st[0]
        slots, frame, fn = self.cur
        if k == "let":
            self.gen_expr(st[2])
            self.emit(f"    str x0, {self.vaddr(slots[st[1]])}")
        elif k == "assign":
            if st[1] not in slots:
                raise SyntaxError(f"函数 {fn} 里没有变量 {st[1]}（先 let）")
            self.gen_expr(st[2])
            self.emit(f"    str x0, {self.vaddr(slots[st[1]])}")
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
            ltop, lend = self.new(), self.new()
            self.emit(f"{ltop}:")
            self.gen_expr(st[1])
            self.emit(f"    cbz x0, {lend}")
            self.gen_block(st[2])
            self.emit(f"    b {ltop}")
            self.emit(f"{lend}:")
        elif k == "return":
            if st[1] is not None:
                self.gen_expr(st[1])
            self.emit(f"    b {fn}_ret")
        elif k == "expr":
            self.gen_expr(st[1])
        else:
            raise SyntaxError(f"没实现的语句 {k}")

    def taddr(self, d):
        _, frame, _ = self.cur
        return f"[x29, #{-(16 + frame) - 8 * (d + 1)}]"

    def push(self, reg="x0"):
        if self.depth >= TEMP_SLOTS:
            raise SyntaxError("表达式太深（临时区只留了 8 层）")
        self.emit(f"    str {reg}, {self.taddr(self.depth)}")
        self.depth += 1

    def pop(self, reg="x1"):
        self.depth -= 1
        self.emit(f"    ldr {reg}, {self.taddr(self.depth)}")

    def vaddr(self, i):
        _, frame, _ = self.cur
        return f"[x29, #{-(16 + frame) + i * 8}]"

    def gen_expr(self, e):
        k = e[0]
        slots, frame, fn = self.cur
        if k == "num":
            v = e[1]
            if -4096 <= v <= 4095:
                self.emit(f"    mov x0, #{v}")
            else:
                self.emit(f"    mov x0, #{v & 0xffff}")
                if v & ~0xffff:
                    self.emit(f"    movk x0, #{(v >> 16) & 0xffff}, lsl #16")
                if v & ~0xffffffff:
                    self.emit(f"    movk x0, #{(v >> 32) & 0xffff}, lsl #32")
                if v < -(2 ** 31) or v >= 2 ** 31:
                    self.emit(f"    movk x0, #{(v >> 48) & 0xffff}, lsl #48")
        elif k == "str":
            lab = self.strlit(e[1])
            self.emit(f"    adrp x0, {lab}\n    add x0, x0, :lo12:{lab}")
        elif k == "var":
            if e[1] not in slots:
                raise SyntaxError(f"函数 {fn} 里没有变量 {e[1]}")
            self.emit(f"    ldr x0, {self.vaddr(slots[e[1]])}")
        elif k == "un":
            self.gen_expr(e[2])
            self.emit("    neg x0, x0")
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
            else:
                raise SyntaxError(f"没实现的运算符 {op}")
        elif k == "call":
            name, args = e[1], e[2]
            if name not in self.fns:
                raise SyntaxError(f"没定义函数 {name}")
            if len(args) > 4:
                raise SyntaxError(f"{name} 参数过多（v0.1 最多 4 个）")
            base = self.depth
            for a in args:
                self.gen_expr(a)
                self.push()
            for i, _ in enumerate(args):
                self.emit(f"    ldr x{i}, {self.taddr(base + i)}")
            self.depth = base
            self.emit(f"    bl {name}")
        else:
            raise SyntaxError(f"没实现的表达式 {k}")


def build_asm(src):
    fns = Parser(tokenize(src)).program()
    if "main" not in fns:
        raise SyntaxError("星语程序必须有 fn main()")
    return Codegen(fns).gen()


def main():
    ap = argparse.ArgumentParser(description="星语编译器（.xn → .asp）")
    ap.add_argument("src")
    ap.add_argument("-o", "--out", default=None)
    ap.add_argument("-S", "--asm", action="store_true", help="只出 .s")
    ap.add_argument("--title", default=None, help="应用标题（默认用文件名）")
    ap.add_argument("--keep", action="store_true", help="保留中间 .s/.elf")
    args = ap.parse_args()

    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cross = os.environ.get("CROSS", "aarch64-linux-gnu-")
    src = open(args.src, encoding="utf-8").read()
    name = os.path.splitext(os.path.basename(args.src))[0]
    out = args.out or os.path.join("build", name + ".asp")
    asm = build_asm(src)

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
    ld = [cross + "ld", "-T", os.path.join(root, "libc", "aster_user.ld"), "-z", "max-page-size=0x1000",
          "-o", epath,
          os.path.join(root, "build", "libc", "start.o"), opath,
          os.path.join(root, "build", "libc", "libasterlibc.a")]
    subprocess.run(ld, check=True)
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    pkgtool = os.path.join(root, "..", "aster-pkg", "tools", "pkgtool.py")
    subprocess.run([sys.executable, pkgtool, "asp", epath, out, "--title", args.title or name], check=True)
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

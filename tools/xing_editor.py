#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""xing_editor.py —— 跨平台星语编写器。

使用 Python 标准库 Tkinter，可在 Windows / Linux / macOS / Termux（需 python-tk）运行。
支持：打开/保存 .xn、语法高亮、解释运行、语法检查、Aster .asp 编译、词法目录查看。
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

from xing_lexicon import LEXICON_COUNT, LEXICON_VERSION, by_family  # noqa: E402

KEYWORDS = {
    "let", "fn", "return", "if", "else", "while", "for", "print", "break",
    "continue", "true", "false", "do", "loop", "elif", "switch", "case",
    "default", "struct", "enum", "class", "import", "export", "const",
    "mut", "var", "type", "async", "await", "try", "catch", "finally",
    "throw", "assert", "in", "and", "or", "not", "as", "sizeof", "extern",
}
BUILTINS = {
    "len", "abs", "min", "max", "sum", "int", "str", "bool", "float",
    "range", "append", "join", "split", "upper", "lower", "replace",
    "trim", "find", "substr", "format", "sqrt", "pow", "floor", "ceil",
    "round", "clamp", "read_file", "write_file", "exists", "platform",
}


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    try:
        import tkinter as tk
        from tkinter import filedialog, messagebox, ttk
    except ImportError:
        print("当前 Python 缺少 Tkinter。Linux/Termux 可安装 python3-tk；"
              "Windows/macOS 官方 Python 通常自带。命令行仍可使用 xing run/check/compile。")
        return 3

    class Editor:
        def __init__(self, root, initial=None):
            self.root = root
            self.path = initial
            root.title(f"星语编写器 {LEXICON_VERSION}")
            root.geometry("900x620")
            root.minsize(720, 480)

            self._build_menu()
            self._build_toolbar()
            self._build_body()
            self._bind_events()
            if initial and os.path.exists(initial):
                self.open_path(initial)
            else:
                self.editor.insert("1.0", "// 星语编写器：Ctrl+S 保存，F5 解释运行，F7 检查，F8 编译\nfn main() {\n    print(\"hello xing\\n\");\n    return 0;\n}\n")
                self.highlight()

        def _build_menu(self):
            menubar = tk.Menu(self.root)
            filem = tk.Menu(menubar, tearoff=0)
            filem.add_command(label="打开...", accelerator="Ctrl+O", command=self.open_dialog)
            filem.add_command(label="保存", accelerator="Ctrl+S", command=self.save)
            filem.add_separator()
            filem.add_command(label="退出", command=self.root.destroy)
            menubar.add_cascade(label="文件", menu=filem)

            runm = tk.Menu(menubar, tearoff=0)
            runm.add_command(label="解释运行", accelerator="F5", command=self.run)
            runm.add_command(label="语法检查", accelerator="F7", command=self.check)
            runm.add_command(label="编译 .asp", accelerator="F8", command=self.compile)
            runm.add_command(label="词法目录", command=self.show_lexicon)
            menubar.add_cascade(label="运行", menu=runm)
            self.root.config(menu=menubar)

        def _build_toolbar(self):
            bar = ttk.Frame(self.root, padding=(8, 6))
            bar.pack(fill="x")
            ttk.Button(bar, text="打开", command=self.open_dialog).pack(side="left", padx=2)
            ttk.Button(bar, text="保存", command=self.save).pack(side="left", padx=2)
            ttk.Button(bar, text="检查", command=self.check).pack(side="left", padx=2)
            ttk.Button(bar, text="运行", command=self.run).pack(side="left", padx=2)
            ttk.Button(bar, text="编译 ASP", command=self.compile).pack(side="left", padx=2)
            ttk.Button(bar, text="词法目录", command=self.show_lexicon).pack(side="left", padx=2)
            self.path_var = tk.StringVar(value="未命名.xn")
            ttk.Label(bar, textvariable=self.path_var).pack(side="right", padx=8)

        def _build_body(self):
            paned = ttk.Panedwindow(self.root, orient="vertical")
            paned.pack(fill="both", expand=True, padx=8, pady=(0, 8))

            edit_frame = ttk.Frame(paned)
            self.editor = tk.Text(edit_frame, wrap="none", font=("Consolas", 12), undo=True)
            yscroll = ttk.Scrollbar(edit_frame, orient="vertical", command=self.editor.yview)
            self.editor.configure(yscrollcommand=yscroll.set)
            self.editor.pack(side="left", fill="both", expand=True)
            yscroll.pack(side="right", fill="y")
            self.editor.tag_configure("keyword", foreground="#c678dd")
            self.editor.tag_configure("builtin", foreground="#61afef")
            self.editor.tag_configure("string", foreground="#98c379")
            self.editor.tag_configure("number", foreground="#d19a66")
            self.editor.tag_configure("comment", foreground="#7f8c9b")
            self.editor.tag_configure("operator", foreground="#e06c75")
            paned.add(edit_frame, weight=3)

            out_frame = ttk.LabelFrame(paned, text="输出", padding=4)
            self.output = tk.Text(out_frame, height=12, font=("Consolas", 10), bg="#111820", fg="#d7e3ee")
            out_scroll = ttk.Scrollbar(out_frame, orient="vertical", command=self.output.yview)
            self.output.configure(yscrollcommand=out_scroll.set)
            self.output.pack(side="left", fill="both", expand=True)
            out_scroll.pack(side="right", fill="y")
            paned.add(out_frame, weight=1)

        def _bind_events(self):
            self.root.bind("<Control-o>", lambda e: self.open_dialog())
            self.root.bind("<Control-s>", lambda e: self.save())
            self.root.bind("<F5>", lambda e: self.run())
            self.root.bind("<F7>", lambda e: self.check())
            self.root.bind("<F8>", lambda e: self.compile())
            self.editor.bind("<KeyRelease>", lambda e: self.highlight())

        def log(self, text):
            self.output.insert("end", text + "\n")
            self.output.see("end")

        def open_dialog(self):
            path = filedialog.askopenfilename(title="打开星语源码", filetypes=[("星语源码", "*.xn"), ("所有文件", "*.*")])
            if path:
                self.open_path(path)

        def open_path(self, path):
            try:
                with open(path, "r", encoding="utf-8") as f:
                    content = f.read()
            except OSError as e:
                messagebox.showerror("打开失败", str(e))
                return
            self.path = path
            self.path_var.set(path)
            self.editor.delete("1.0", "end")
            self.editor.insert("1.0", content)
            self.highlight()
            self.log(f"已打开 {path}")

        def save(self):
            if not self.path:
                path = filedialog.asksaveasfilename(defaultextension=".xn", filetypes=[("星语源码", "*.xn")])
                if not path:
                    return
                self.path = path
            with open(self.path, "w", encoding="utf-8") as f:
                f.write(self.editor.get("1.0", "end-1c"))
            self.path_var.set(self.path)
            self.log(f"已保存 {self.path}")

        def ensure_saved(self):
            if not self.path:
                self.save()
            return bool(self.path)

        def highlight(self):
            text = self.editor.get("1.0", "end-1c")
            for tag in ("keyword", "builtin", "string", "number", "comment", "operator"):
                self.editor.tag_remove(tag, "1.0", "end")
            patterns = [
                ("comment", r"//[^\n]*|#[^\n]*"),
                ("string", r'"(?:\\.|[^"\\])*"'),
                ("number", r"\b\d+(?:\.\d+)?\b"),
                ("operator", r"==|!=|<=|>=|&&|\|\||\+=|-=|\*=|/=|<<|>>|[+\-*/%<>!=&|^~?:]"),
            ]
            for tag, pattern in patterns:
                for m in re.finditer(pattern, text):
                    start = f"1.0+{m.start()}c"
                    end = f"1.0+{m.end()}c"
                    self.editor.tag_add(tag, start, end)
            for word in re.finditer(r"[A-Za-z_][A-Za-z0-9_]*", text):
                w = word.group(0)
                tag = "keyword" if w in KEYWORDS else "builtin" if w in BUILTINS else None
                if tag:
                    self.editor.tag_add(tag, f"1.0+{word.start()}c", f"1.0+{word.end()}c")

        def run_tool(self, tool, args, title):
            if not self.ensure_saved():
                return
            self.log(f"$ {title}")
            try:
                p = subprocess.run([sys.executable, os.path.join(HERE, tool), *args],
                                   cwd=ROOT, text=True, capture_output=True, timeout=120)
                if p.stdout:
                    self.log(p.stdout.rstrip())
                if p.stderr:
                    self.log(p.stderr.rstrip())
                self.log(f"退出码 {p.returncode}")
            except subprocess.TimeoutExpired:
                self.log("超时：工具执行超过 120 秒")
            except OSError as e:
                self.log(f"无法启动工具：{e}")

        def run(self):
            self.run_tool("xingrun.py", [self.path], "解释运行")

        def check(self):
            self.run_tool("xingc.py", ["--check", self.path], "语法检查")

        def compile(self):
            if not self.ensure_saved():
                return
            name = os.path.splitext(os.path.basename(self.path))[0]
            out = os.path.join(ROOT, "build", name + ".asp")
            os.makedirs(os.path.dirname(out), exist_ok=True)
            self.run_tool("xingc.py", [self.path, "-o", out, "--title", name], "编译 ASP")

        def show_lexicon(self):
            counts = "\n".join(f"{family}: {len(entries)}" for family, entries in by_family().items())
            messagebox.showinfo("星语词法目录", f"版本 {LEXICON_VERSION}，共 {LEXICON_COUNT} 个词法符号\n\n{counts}")

    root = tk.Tk()
    Editor(root, initial=argv[0] if argv else None)
    root.mainloop()
    return 0


if __name__ == "__main__":
    sys.exit(main())

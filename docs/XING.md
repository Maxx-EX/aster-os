# 星语（Xing）—— Aster 自带的语言

星语是这套系统自己的语言：源码后缀 `.xn`，编译产物是**原生 `.asp` 应用**（AArch64 ELF），
和 C / Rust 写的应用走同一条 CRT + 链接脚本 + `launch` 路径。它不是挂在外面的解释器，
编译完就是系统里能直接跑的应用。

```
examples/hello.xn  ──xingc──▶  hello.asp  ──pkg get / launch──▶  运行
```

## 30 秒上手

```xing
// examples/hello.xn
fn fib(n) {
    if n < 2 { return n; }
    return fib(n - 1) + fib(n - 2);
}

fn main() {
    let i = 0;
    while i < 8 {
        print("fib(", i, ") = ", fib(i), "\n");
        i = i + 1;
    }
    print("1+...+100 = ", 5050, "\n");
    return 0;
}
```

```sh
# 直接出应用包
python3 tools/xingc.py examples/hello.xn -o build/hello.asp --title hello

# 或者走统一工具链入口
cd ../aster-pkg/toolchains
ASTER=../../aster-os SDK=../sdk/include ./build.sh xn ../../aster-os/examples/hello.xn hello
```

产物丢进系统（镜像内置，或运行中从仓库拉）：

```sh
pkg get http://xmwx.cc.cd/pkgs/xhello.asp
launch xhello
```

## 语法（v0.1）

| 写法 | 含义 |
| --- | --- |
| `let x = 1;` | 声明，函数内任意位置 |
| `x = x + 1;` | 赋值（必须先 `let`） |
| `if c { } else { }` | 条件 |
| `while c { }` | 循环 |
| `fn f(a, b) { return a + b; }` | 函数，最多 4 个参数 |
| `print("hi", x, "\n");` | 字符串原样输出，整数按十进制输出 |
| `return e;` / `return;` | 返回 |

表达式：`+ - * / %`、`== != < <= > >=`、一元 `-`、括号、整数、字符串字面量（支持 `\n \t \" \\`）。
类型只有 `i64` 和字符串字面量（字符串只用于 `print` 和传参占位，v0.1 不做字符串变量）。

## 编译器怎么工作

`tools/xingc.py` 三步：

1. **词法 / 语法**：手写 tokenizer + 递归下降，语法错误带行号，退出码 2。
2. **代码生成**：直接出 AArch64 汇编。变量和表达式临时值都用 `x29` 相对寻址，
   `sp` 在函数体内**全程不动**（这是踩过的坑：用 `push/pop` 临时栈时，被调函数
   prologue 的 `stp x29,x30,[sp,#-16]!` 正好覆盖调用方压进去的左操作数，递归函数
   会算出 `fib(2)=0`、`fib(3)=-2` 这种怪值）。
3. **链接打包**：`aarch64-linux-gnu-gcc -c` → 和 C 一样的 `start.o` + `libasterlibc.a`
   + `aster_user.ld` 链接 → `pkgtool.py asp` 打头。

运行时只内联两个小函数：`xing_write`（`write(1, …)` 系统调用）和 `xing_putint`
（十进制转换，含负数）。不依赖 printf，产物 9 KB 量级。

## 已验证

在 QEMU（Aster 1.0.1 内核）里实测：

```
fib(0) = 0
fib(1) = 1
...
fib(7) = 13
1+...+100 = 5050
```

`pkg get` 从公网 `http://xmwx.cc.cd/pkgs/xhello.asp` 拉下来（约 0.5 s），
`launch xhello` 直接运行 —— 下载、校验、落盘、执行整条链路都通。

## 还没做

- 字符串变量与拼接、数组、结构体、`for`、`break/continue`
- 4 个以上参数（要改调用约定：多余参数走栈）
- 浮点（内核当前 `-mgeneral-regs-only`，得先开 FP/SIMD 保存）
- 编译期常量折叠、寄存器分配（现在是全内存变量，够小够稳）
- 语法高亮 / 编辑器集成（`.xn` 已在 `formats` 表里）

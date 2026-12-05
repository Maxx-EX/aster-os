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

## 语法（v0.2）

| 写法 | 含义 |
| --- | --- |
| `let x = 1;` | 标量声明，函数内任意位置 |
| `let a[8];` | 数组，8 个 i64，下标 0..7 |
| `a[i] = a[i] + 1;` | 数组读写 |
| `x = 1;` `x += 2;` `x -= 3;` `x *= 4;` `x /= 5;` | 赋值 / 复合赋值 |
| `if c { } else if c2 { } else { }` | 条件（else if 直接接） |
| `while c { }` | 循环 |
| `for (i = 0; i < n; i += 1) { }` | C 风格 for，三段都可省 |
| `break;` `continue;` | 跳出 / 下一轮（必须在循环里） |
| `fn f(a, b) { return a + b; }` | 函数，最多 4 参数，可递归 |
| `print("hi", x, "\n");` | 字符串原样输出，整数十进制输出 |
| `return e;` / `return;` | 返回 |

表达式优先级：`\|\|` < `&&` < `== !=` < `< <= > >=` < `+ -` < `* / %` < 一元 `- !`。
`&& ||` 是短路的（左边定结果就不算右边）。整数是 64 位有符号；字符串只作为字面量
（可 `print`、可当函数实参，v0.2 还没有字符串变量）。

## 专用界面：星语工作台（xide）

系统里内置一个应用 `星语工作台`（`launch xide`），就是这个语言的专用编辑器：

- 语法高亮：关键字橙、函数名蓝、字符串绿、数字蓝、注释灰、运算符紫
- 行号 + 当前行高亮 + 底部状态栏（`L/C` 与实时检查）
- 实时检查：字符串没闭合、括号没配平会立刻在状态栏标红
- `Ctrl+S` 保存到 AFS 的 `/xing.xn`，下次打开接着编辑；`Esc` 退出
- 内置一份示例（fib + 数组平方和），打开就能改

窗口上限已提到 720×480（工作台实际 704×458，帧缓冲 2 MiB），所以它长这样：
一块代码面板 + 一行状态，没有多余装饰。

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

## 装工具链（三种方式）

```sh
# 1) 仓库里直接用
python3 tools/xingc.py app.xn -o build/app.asp

# 2) 一键装到 ~/.local（从官网包仓库拉，校验 sha256）
sh tools/get-xing.sh

# 3) 在 Aster 里拉（进 AFS，方便带到别的机器/离线留存）
pkg pull http://xmwx.cc.cd/pkgs/toolchain/xing-0.2.0.tar.gz
```

第二种装法自带 `sysroot/`（`start.o`、`libasterlibc.a`、`aster_user.ld`），
所以脱离 aster-os 仓库也能编 —— 只要机器上有 `aarch64-linux-gnu-gcc`。
包仓库索引在 `http://xmwx.cc.cd/pkgs/index.txt`，应用用 `pkg get`、工具链用 `pkg pull`。

## 已验证

在 QEMU（Aster 1.0.2 内核）里实测：

```
fib(0) = 0
fib(1) = 1
...
fib(7) = 13
1+...+100 = 5050
```

v0.2 新语法（`examples/arrays.xn`，同一台 QEMU 里跑）：

```
sum sq = 285        // let a[10] + for + a[i] 读写
hit 49 at 7         // while + break
logic ok            // && || 短路
fib7=13             // 递归
```

`pkg get` 从公网 `http://xmwx.cc.cd/pkgs/xhello.asp` 拉下来（约 0.5 s），
`launch xhello` 直接运行 —— 下载、校验、落盘、执行整条链路都通。

## 还没做

- 字符串变量与拼接、结构体、`else` 表达式、`switch`
- 4 个以上参数（要改调用约定：多余参数走栈）
- 数组越界检查（现在不查，越界会踩到相邻变量）
- 浮点（内核当前 `-mgeneral-regs-only`，得先开 FP/SIMD 保存）
- 编译期常量折叠、寄存器分配（现在是全内存变量，够小够稳）
- 语法高亮 / 编辑器集成（`.xn` 已在 `formats` 表里）

## 全部写法（v0.3）

| 类别 | 写法 | 例 |
|---|---|---|
| 变量 | `let x = 表达式;` | `let n = 7;` |
| 数组 | `let a[N];`、`a[i]` 读/写 | `a[3] = a[1] + a[2];` |
| 函数 | `fn f(p1, p2) { … }`，最多 4 参，可递归 | `fn fib(n) { … }` |
| 分支 | `if` / `else if` / `else` | `if (n < 2) { return n; } else { … }` |
| 循环 | `while` / `for` / `do…while` / `loop` | `do { i += 1; } while (i < 5);` |
| 跳转 | `break` / `continue` / `return [e];` | `loop { if (k > 3) { break; } }` |
| 输出 | `print("文字", 值, "\n");` 可混排 | `print("sum=", s, "\n");` |
| 算术 | `+ - * / %`、一元 `-` | `x = (a + b) * 2;` |
| 位运算 | `& \| ^ ~ << >>` | `mask = 1 << 5;` |
| 比较 | `== != < <= > >=` | `if (a >= b) { … }` |
| 逻辑 | `&& \|\| !`（短路） | `if (i < n && a[i] != 0) { … }` |
| 三元 | `cond ? a : b` | `m = a > b ? a : b;` |
| 复合赋值 | `+= -= *= /=` | `s += i;` |
| 注释 | `// …` 或 `# …` | `// 一行注释` |

优先级从低到高：`?:` → `||` → `&&` → `|` → `^` → `&` → 比较 → `+ -` → `* / %` → `<< >>` → 一元 `! ~ -` → 调用/下标。

实测（`examples/syntax.xn`）：`and=8 or=14 xor=6 shl=32 shr=32 not=-1 tern=7 do=10 loop=3`。

## 打开与关联

- dock 第五格「Xn 星语」、侧栏第 5 项：点开工作台。
- 文件管理器里双击（或回车）`.xn` → 直接进工作台并载入该文件；`.asp` 双击直接运行。
- 命令行也可以带文件：`launch xide xing.xn`。

## v1.0.6 跨平台工具链与 766 个词法符号

v1.0.6 把星语从“Aster 内编译器”扩展为“编译器 + 解释器 + 编写器 + 多平台发行包”：

```sh
python3 tools/xing.py run examples/hello.xn       # 跨平台解释器直接运行
python3 tools/xing.py check examples/syntax.xn   # 语法检查
python3 tools/xing.py compile examples/hello.xn -o build/hello.asp
python3 tools/xing.py edit examples/hello.xn       # Tkinter 图形编写器
python3 tools/xing.py lexicon                     # 查看词法目录统计
python3 tools/test-xing.py                        # 离线回归
```

- `tools/xingc.py`：Aster 原生编译器，`.xn` → AArch64 汇编 → ELF → `.asp`。
- `tools/xingrun.py`：树遍历解释器，Windows / Linux / macOS / Termux 只需 Python 3.9+。
- `tools/xing_editor.py`：跨平台编写器，支持高亮、打开/保存、解释运行、检查、编译和词法目录查看。
- `tools/xing_lexicon.py`：数据驱动词法目录，v1.0.6 共 **766 个唯一符号**，覆盖核心语法、类型、运算符、内建函数、标准库、XUI 布局、平台和编辑器词法。
- `docs/XING-LEXICON.md`：由词法目录生成的完整 Markdown 表。
- `docs/PLATFORM.md`：Linux、Windows、macOS、Termux、树莓派和 ISO/IMG 资产矩阵。

词法目录中的 `native` 表示当前编译器/解释器/XUI 编译器已经实现；`highlight` 表示编辑器、词法分析和文档已识别，运行时能力会按版本继续开放。766 是词法符号数量，不等同于 766 个已完成运行时特性。

### 解释器支持范围

`xingrun` 与 `xingc` 共用词法和递归下降 Parser，当前可执行：

- `let` 标量与定长数组、数组下标读写；
- `if / else`、`while`、`for`、`do-while`、`loop`、`break`、`continue`；
- 函数、递归、`return`、三元表达式、短路逻辑；
- 算术、比较、位运算、复合赋值；
- `print`、`len`、`abs`、`min`、`max`、`sum`、`int`、`str`、`range`、字符串/文件/JSON 等内建函数的一部分。

解释器用于主机侧快速验证和教学；Aster OS 内发布的 `.asp` 仍由 `xingc` 编译为原生 AArch64 应用。

### 多平台包

- Linux/macOS：`aster-xing-1.0.6-linux.tar.gz`，含 `xing` shell 启动器。
- Windows：`aster-os-1.0.6-windows-xing.zip` / `aster-xing-1.0.6-windows.zip`，含 `xing.bat` 与 `xing-editor.bat`。
- Termux：`aster-xing-1.0.6-termux.zip`，含 `termux-xing.sh`；图形编辑器需 `python-tk`。
- 全平台：`aster-xing-1.0.6-all-platforms.zip` 与 `aster-xing-1.0.6.tar.gz`。

## 同包发布的 UI 语言

`.xui` 声明式界面和星语同一个发行包，见 [XUI.md](XUI.md)。v1.0.6 新增 `hbox/vbox/grid` 容器、`tabs/table/slider/progress/checkbox/switch/input` 等布局控件，详见 [XUI.md](XUI.md)。

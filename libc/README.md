# AsterLibc 0.1.0

Aster OS（ARM64 原创内核）配套的用户态 C 库。**不依赖任何现成 libc**：
没有 glibc、没有 musl，syscall 编号用的是 Aster 自己的（不是 Linux ABI）。

```
$ libc
PRINTF-OK -42 beef 00001234 str Z
HEAP-OK
STR-OK
THREAD-A tls=0x444022a0
THREAD-B tls=0x444022e0
PTHREAD-OK
LIBC-OK
```

## 组成

| 头文件 | 内容 |
| --- | --- |
| `aster/sys.h` | 内核 syscall 包装：`write` `exit` `sleep` `fork` `execve` `wait` `clone` |
| `aster/stdio.h` | `printf`（`%d %u %x %p %s %c %%`，0 填充与最小宽度）、`puts`、`putchar` |
| `aster/stdlib.h` | slab `malloc`（16/32/64/128/256/512/1024/2048 八档 + 大块 first-fit）、`free`、`calloc`、`realloc`、`atoi`、`exit` |
| `aster/string.h` | `memcpy` `memset` `memmove` `memcmp` `strlen` `strcmp` `strncmp` `strcpy` `strncpy` `strchr` |
| `aster/pthread.h` | `pthread_create` `pthread_join` `pthread_self`（TCB 指针放 `TPIDR_EL0`） |

## 内存布局（必须遵守）

| 区域 | 地址 | 说明 |
| --- | --- | --- |
| 代码 | `0x44400000` | 一页 4 KiB，`R|X`，`.text` + `.rodata` |
| 数据/堆 | `0x44402000`–`0x44422000` | 128 KiB，内核 data VMA 缺页自动补零页 |
| 栈 | 顶 `0x444F0000` | 主线程由内核给，线程栈由 `pthread_create` 从堆里 `malloc` |

链接脚本固定这两个 `PT_LOAD`，并且**必须**加 `-z max-page-size=0x1000`，
否则 ld 会按 64 KiB 对齐，把数据段推到 VMA 之外（内核会拒绝加载）。

## 构建

```sh
CROSS=aarch64-linux-gnu-
$CROSS-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib -Iinclude \
    src/malloc.c src/printf.c src/string.c src/pthread.c
$CROSS-gcc -c -mgeneral-regs-only -ffreestanding -nostdlib src/start.S
$CROSS-ar rcs libasterlibc.a malloc.o printf.o string.o pthread.o
$CROSS-ld -T aster_user.ld -z max-page-size=0x1000 -o app.elf \
    app.o start.o libasterlibc.a
```

`tools/build.sh` 把上面封装成一条命令：`sh tools/build.sh examples/libcdemo.c demo.elf`。

## 放进 Aster 运行

Aster 的 `elf <名字>` 命令从 AsterFS 读 ELF：把 `demo.elf` 拷到镜像的 `/demo`，
启动后 `elf demo` 即可。内核侧 `load_elf` 校验两段地址、权限与 4 KiB 代码页。

## 已知限制（如实记录）

- 代码段（含 `.rodata`）必须 ≤ 4 KiB。P4-2 只开了用户代码一页；动态链接（P4-6）会放开。
- `printf` 没有浮点：内核当前按 `-mgeneral-regs-only` 编，用户侧浮点 ABI 还没定。
- `free` 不合并相邻块；大块 first-fit 不切分（长时间跑会碎，够 demo 用）。
- 没有 mutex / cond / 线程取消：需要 futex，排在 P4-8 之后。
- 没有 `read`/`seek` 封装：内核的 fd 编号尚未稳定，先不给错的口径。
- 无线程局部存储段（`__thread`）；TLS 只保证 `TPIDR_EL0` 是每任务独立。

## 许可

MIT，与 Aster OS 主仓库一致。署名：无定工作室 · `programmingscience@foxmail.com`

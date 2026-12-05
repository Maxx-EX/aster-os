# Aster 应用 SDK：用 C 给星芒写程序

Aster 的用户程序是**纯 C + 静态链接的 AArch64 ELF**，不需要任何动态库、不需要自带字模，
编译产物再用 `tools/mkapp.py` 裹一层 `.asp` 应用包，打进镜像的 AFS 文件系统，
开机后 shell 里 `apps` 看包、`launch <名字>` 就能跑。

整条链路只有四步：

```
用户 .c  ──gcc/ld──▶  ELF  ──mkapp.py──▶  .asp 包  ──mkafs──▶  镜像里的 /xxx.asp
                                                                      │
                                          shell: apps / launch xxx  ◀─┘
```

---

## 1. 三十行就能开一扇窗

`user/helloapp.c` 就是最小可运行示例（已随镜像发布，`launch hello` 直接跑）：

```c
#include <aster/stdio.h>
#include <aster/sys.h>

#define WIN_W 240
#define WIN_H 150
#define SYS_WIN_CREATE   1070
#define SYS_WIN_MAP      1071
#define SYS_WIN_PRESENT  1072
#define SYS_WIN_POLL     1073
#define SYS_WIN_CLOSE    1074
#define SYS_WIN_TEXT     1075
#define SYS_WIN_TEXT_CLEAR 1076

int main(void) {
    long win = ast_sys3(SYS_WIN_CREATE, (long)"Hello · 示例", WIN_W, WIN_H);
    if (win < 0) return 1;
    long addr = ast_sys3(SYS_WIN_MAP, 0, 0, 0);   // 返回 0x44480000
    unsigned int *fb = (unsigned int *)addr;
    for (int y = 0; y < WIN_H; y++)
        for (int x = 0; x < WIN_W; x++)
            fb[y * WIN_W + x] = 0x1a2030;         // 直接写像素，0xRRGGBB
    ast_sys3(SYS_WIN_TEXT_CLEAR, 0);
    ast_sys3(SYS_WIN_TEXT, 14, 16, (long)"Hello, Aster!");
    ast_sys3(SYS_WIN_PRESENT, 0, 0, 0);

    int ev[3];
    while (1) {
        long r = ast_sys3(SYS_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) break;                        // 用户点了关闭圆点
        if (r == 1 && ev[0] == 1 && (ev[1] == 'q' || ev[1] == 27)) break;
        ast_sys1(SYS_SLEEP, 12);
    }
    ast_sys1(SYS_WIN_CLOSE, 0);
    return 0;
}
```

**窗口尺寸上限 720×480**，帧缓冲映射在 `0x4480_0000`，最多 512 页（2 MiB），页表按需建立。
开小于上限的窗口完全没问题（内核按你给的宽高合成与呈现）。

## 2. 应用窗口的六个系统调用

| 号 | 名字 | 参数 | 说明 |
|---|---|---|---|
| 1070 | win_create | title\*, w, h | 开窗（只允许一个应用窗）；w ≤ 320、h ≤ 200 |
| 1071 | win_map | — | 映射 256 KiB 帧缓冲，返回 `0x44480000`；像素格式 `0x00RRGGBB`，行跨 = w |
| 1072 | win_present | — | 把帧缓冲上屏（内核还会叠加文字层） |
| 1073 | win_poll | ev[3]\* | 取一个事件：`1 键盘` / `2 点击(内容区相对坐标)` / `3 关闭` |
| 1074 | win_close | — | 关窗 |
| 1075 | win_text | x, y, s\* | 往内核文字层登记一行（用系统 UI 字体，中文也支持） |
| 1076 | win_text_clear | — | 清空文字层（重绘前调用） |

> **文字层**的意义：程序不用带字模、不用自己画字，直接把字符串交给内核画。
> `present` 时内核按「先用户像素、后文字层」的顺序合成。

事件结构是三个 `int`：`ev[0]` 类型，`ev[1]/ev[2]` 载荷。
**一定要用 `int ev[3]`，不能用 `long`**——用 `long` 时第二个字段会混进 `ev[0]` 的高 32 位。

## 3. 普通文件与目录

文件管理器 `user/afiles.c` 演示了完整读目录流程：

```c
long fd = ast_open("/", 0);                       // 必须用 libc 的 ast_open，别手拼 openat 参数
unsigned char buf[32 * 32];
int n;
while ((n = (int)ast_sys3(SYS_READDIR, fd, (long)buf, sizeof(buf))) > 0) {
    int per = n / 32;
    for (int i = 0; i < per; i++) {
        unsigned char *e = buf + i * 32;          // ino4 | typ2 | namelen2 | name24
        int nl = e[6] | (e[7] << 8);
        /* e[8 .. 8+nl] 是文件名，e[4..6] 是类型：1 普通文件 / 2 目录 */
    }
}
ast_sys1(SYS_CLOSE, fd);
```

其它常用调用：`56 openat`、`61 readdir`、`63 read`、`64 write`、`93 exit`、`1000 sleep`、
`113 clock_gettime`、`278 getrandom`、`220 fork`、`221 execve`。

## 4. 打包：mkapp.py

```bash
python3 tools/mkapp.py build/user/helloapp.elf "Hello 示例" build/apps/helloapp.asp
```

`.asp` 头 32 字节：

| 偏移 | 长度 | 内容 |
|---|---|---|
| 0 | 4 | `ASPA` 魔数 |
| 4 | 1 | 版本 = 1 |
| 8 | 4 | ELF 起始偏移（小端，固定 32） |
| 12 | 4 | ELF 长度 |
| 16 | 16 | 显示名（UTF-8，最多 15 字节 + `\0`） |

内核的 `task::asp_slice()` 认这个头，把内部 ELF 抽出来交给普通 ELF 加载器，
所以 `.asp` 和裸 ELF 走的是同一条 `PT_LOAD` 映射路径，权限、栈、库槽完全一致。

**接进镜像**只要在 `Makefile` 里加两条规则并塞进 `mkafs` 条目，`make img` 就自动装进去：

```make
$(B)/apps/helloapp.asp: $(HELLOAPP_ELF) tools/mkapp.py
	@python3 tools/mkapp.py $(HELLOAPP_ELF) "Hello 示例" $@
```

## 5. 在系统里运行

```text
$ apps
  应用包（.asp）：
    appdemo.asp      迷你画板         ELF 10664 字节
    afiles.asp       文件管理器        ELF 16656 字节
    helloapp.asp     Hello 示例     ELF 10640 字节
  共 3 个包，ELF 合计 37960 字节；launch <名字> 运行

$ launch hello          # 自动补 .asp，也支持包名前缀匹配
[APP] 应用包「Hello 示例」里的 ELF 10640 字节
[EXEC] helloapp.asp（entry 0x44400000）
  已启动 helloapp.asp（任务 1）

$ launch afiles         # 文件管理器
$ launch appdemo        # 迷你画板
```

## 6. 已随系统发布的内置应用

| 应用 | 启动 | 说明 |
|---|---|---|
| 文件管理器 | `files` / `launch afiles` | 列 AFS 根目录（过滤内核分段）、点行选中、j/k 翻行、滚动条、底部状态 |
| 迷你画板 | `paint` / `launch appdemo` | 渐变色 + 6 色板 + 点击落方块 |
| Hello 示例 | `launch hello` | SDK 最小示例，点哪儿画圆 |

桌面侧栏的「任务」入口会打开任务管理器（`taskmgr` / `monitor` / `mnt` 命令也可打开），
可看物理内存、内存页、任务数、CPU 采样、进程表、AFS 文件占用和应用包数量；
这些数字全部来自同一套内核接口，不是写死的。

## 7. 已知边界

- **无 FPU**：编译带 `-mgeneral-regs-only`，浮点要靠软浮点或整数近似。
- **静态链接**：`.asp` 里的 ELF 必须自带全部代码；动态库（`dlopen`）只在主程序路径可用。
- **单应用窗**：同一时间只有一扇应用窗（P5-5 的约束），开第二扇会返回 `-22`。
- **字模缺字**：内核 UI 字体对极少数字形会回退，标题里生僻字可能显示成别的字。

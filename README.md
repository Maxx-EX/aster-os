# Aster · 星芒

从零写起的 ARM64 系统：**原创引导器 + 原创内核 + 原创三级镜像校验**，不基于任何现有内核（没有 Linux、没有 Zircon、没有 *BSD 的任何代码）。

当前源码版本常量为 **v1.0.11**（唯一来源是仓库根的 `VERSION` 文件，内核与打包脚本都从这里读）。`v1.0.11` 是**安全修复版**：GPT 审计报告里 SEC-001（解锁码可由公开 EX3 复现）与 SEC-002（激活码三层 HMAC 无真正秘密）都实测成立，这版把两者一起换成 **RSA-2048 签名授权**——内核只嵌公钥（`kernel/src/dlkey.rs`，指纹 `3E44BBB81D0F0593`），私钥留在开发机；解锁要 `dl-unlock.sig`（消息绑本机 EX3），测试激活要 `dl-test.sig`（消息绑 6 位编号，换号即失效）。旧的 16 位派生码与三层 HMAC 链已整体删除，`dl` / `dl info` 不再打印任何能算出授权的东西。同时修 SEC-005：`kernel/src/vfs.rs` 的 16 个 fd 槽加上任务归属，SVC 入口把 `sched::current_id()` 交给 VFS，一个任务再也不能 `read/close` 别的任务的文件句柄。新增 `dl selftest`（编译期固定签名自检）、`tools/aster-unlock.py`（keygen/pubkey/unlock/test/verify），审计结论见 [docs/security-audit-v1.0.11.md](docs/security-audit-v1.0.11.md)。`make test` 现为 57 项回归全绿。`v1.0.10` 拆底层写死限制（ELF 最多 8 段、动态读缓冲走页帧池 40 KiB、引导器内核分段上限 128 段，新增 `user/seg3.S` 三段 ELF 反证）。`v1.0.9` 让包索引出现真包（`apps` 类 5 个真 ELF，`pkg run` 直接跑，其余 310 个如实标“索引占位”）。更早：v1.0.8 补浏览器表格排版，v1.0.7 做 LTO / 版本单点 / 可复现打包，v1.0.6 落星语工具链与四平台发行包。系统侧延续用户态调度、图形桌面、网络、AsterFS、包管理、多语言 SDK、树莓派双分区镜像、开发者模式和桌面任务管理器（`make test-elf` 另有 8 项 ELF 断言，`python3 tools/test-xing.py` 覆盖星语解释器与 XUI 生成）。

- 内核把程序装进只属于它的 4 KiB 代码页和栈页，切到 EL0 执行，程序只能通过 `svc` 请求内核做事；每 2 ms 定时器中断打断一次，调度器在任务之间轮转。
- ramfb/virtio-gpu 图形通路把内存帧缓冲交给 QEMU 的显示器，画的是**桌面**：顶栏、左侧六格图标（终端 / 系统 / 网络 / 浏览 / 星语 / 任务）、带标题栏的窗口、底部 dock 与状态灯。窗口能拖、能收进 dock、能最大化与还原，底是毛玻璃；侧栏「任务」可直接打开任务管理器。
- **键盘能用了**：virtio-input 驱动把 Linux 键码翻成 ASCII，字符环喂给 shell——在 VNC 画面里直接敲命令，不必再开串口。
- **网络是真的在内核里**：virtio-net 驱动 + 自研 ARP/ICMP/TCP + HTTP 服务，宿主的 `curl` 打进来能拿到 Aster 自己生成的页面。桌面网络窗可扫描/选择热点并通过软键盘输入密码；QEMU virt 没有 802.11 硬件，`wifi demo` 仅演示界面状态，不代表真实 WiFi 联网。
- **包分真假两类，界面上不再含糊**：索引 315 个包 / 12 类，其中 `apps` 类 5 个带真 ELF（`pkg run` 直接跑），其余 310 个按名称 CRC 生成 352–735 字节占位体并在描述里写明“索引占位，无二进制”；远程包仍按魔数、头长、长度、CRC32 和包名逐项校验。
- **aedit 可从桌面打开**：640×420 编辑器支持鼠标点击按 UTF-8 显示宽度定位到代码行，点击其他行后可继续输入；事件批量排空并合并重绘，减少偶发卡死。
- **内核崩了也留证据**：panic 与 EL1 致命异常统一进 `crash.rs`，串口先打全现场，有屏幕时再画一张 `KERNEL PANIC`（SP/LR/ESR/FAR/SPSR/TTBR0 + 文件:行:原因），然后停机——不静默死循环。

- **界面抗锯齿**：字模从二值改成 4-bit 灰度，绘制时按覆盖率混合；窗口与图标是圆角（角落算到圆心的距离），带三层柔和投影和玻璃质感的高光边。1011 个汉字的点阵加起来约 126 KiB，全部在 `.rodata` 里，不依赖任何 GPU。

鼠标、窗口管理、磁盘与 AsterFS、ELF64 加载器、设置面板、关机重启、桌面任务管理器都已落地；EXE 转译、树莓派真机 AFS 挂载、BCM43438/SDIO/WPA2 真机 WiFi、Windows 原生物理盘写入仍是边界，见 [docs/roadmap.md](docs/roadmap.md)。

---

## APK 容器

`apk` 列目录、取 `classes.dex` 头、校验二进制 XML；`apk2` 走 DEFLATE 解压（stored / 固定 Huffman / 动态 Huffman 三条路径 + LZ77 回拷），`assets/demo2.apk` 里 6036 字节的 dex 压到 153 字节，解回来长度与 FNV-1a 指纹都对得上。

## 跑一个 APK

`dex` 打印 DEX 结构（字符串、类型、方法、类，带 adler32 校验）；`dex run` 真正执行 `Lcom/aster/Main;->run()`：const-string 取字符串、invoke-static 桥接到内核打印、return-void 收尾。

样例 DEX 里有一个真程序：循环 `i = 1..5` 累加，用 `if-gt` 跳出、`add-int` 累加、`goto` 回跳，最后打印 `15`。样例 DEX 不是 dx/d8 产物，是 `tools/mkdex.py` 按规范手拼的 536 字节文件（header / map_list / ids / class_defs / data 全手写，checksum 与 sha1 最后回填）。

## 开机动画

冷启动后先播 2.4s 的星芒动画：六个尖依次从黑场里长出来（尖端跟一个光点），缓转，字标淡入上浮，最后六瓣各自散开、画面融到桌面色 —— 全程无外部素材，用内核自带的光栅原语逐像素画。

![boot animation](docs/boot-anim.png)

| 生长 | 散场 |
|---|---|
| ![grow](docs/boot-anim-grow.png) | ![out](docs/boot-anim-out.png) |

无头环境下用 `bootframe <ms>` 定格任意时刻取证（`-display none` 下运行中抓屏必撕裂，不能用）。
## 支持的格式

22 种、5 组，`formats` 一条命令全列（`formats 图形` 只看一组）：

- 磁盘：ADSK 磁盘头、AFS1 文件系统、raw IMG、ISO9660 发行盘
- 可执行：ELF64 静态 / 动态（PLT+GOT）、XCE1 扁平包、DEX 字节码、APK（zip+DEX）
- 应用与包：ASPA `.asp`、AUP1 `.aup`、ASEPKG1 `.ase`、星语源码 `.xn`
- 图形与文档：BMP、PNG、HTML 子集
- 文本与压缩：UTF-8 文本、zlib/deflate、gzip、tar（主机侧）、AFP 刷写流、EX3 指纹

格式表和包索引在开机时还会导出成两个 AFS 文本：`/formats.txt`（每行
`名称 | 魔数 | 命令`）、`/pkgs.txt`（315 个包的 `name ver 分类`）。所以在
aterm 里可以只读地查：

```
A> formats            # 前 10 条 + 命中数
A> pkg gtk            # 关键词过滤包索引
```

三种包的打包工具链单独开源在 [`Maxx-EX/aster-pkg`](https://github.com/Maxx-EX/aster-pkg)：
三份字节级规范、`pkgtool.py`（`asp`/`ase`/`aup`/`inspect`/`verify`/`new`）、
SDK 头和应用模板。在本地打一个应用包就是两条命令：

```sh
python3 tools/pkgtool.py asp build/myapp.elf build/myapp.asp --title "我的应用"
python3 tools/pkgtool.py inspect build/myapp.asp     # 校验偏移/长度并列出标题
```

## 星语（Xing）

系统自带一个自研语言：源码 `.xn`，编译成 AArch64 汇编，再走和 C 一样的
CRT + 链接脚本，产物就是原生 `.asp` —— 不是外挂解释器，`launch` 直接跑。
v0.2 支持数组、`for`、`break/continue`、复合赋值、`&& ||` 短路、递归函数，
系统里还带专用工作台：桌面 dock 的「Xn 星语」一点就开，五语言模式（Ctrl+L 切换），高亮 + 实时检查 + Ctrl+S 存盘。

```sh
python3 tools/xingc.py examples/hello.xn -o build/hello.asp --title hello
# 或在 aster-pkg/toolchains 里：./build.sh xn ../../aster-os/examples/hello.xn hello
```

工具链可以脱离仓库单独装：`sh tools/get-xing.sh`（从官网包仓库拉，sha256 校验，
自带 sysroot），或在系统里 `pkg pull http://xmwx.cc.cd/pkgs/toolchain/xing-0.2.0.tar.gz`。
详见 [`docs/XING.md`](docs/XING.md)。示例输出（QEMU 实测）：

```
fib(0) = 0
fib(1) = 1
...
fib(7) = 13
1+...+100 = 5050
```

## 输入与补丁

键盘走 virtio-input 真事件：方向键 / Delete / Home / End / PgUp / PgDn / 左右 Ctrl，
Ctrl+字母翻成控制字节（Ctrl+C 清当前行、Ctrl+L 等交给对应程序）。鼠标滚轮
（`EV_REL REL_WHEEL`）接进 UI：指针在设置窗里向上滚就往前翻、向下滚往后翻。

```
$ in
  键盘  已就绪（事件 0）
  鼠标  已就绪（事件 0，滚轮 0）  光标 (760, 600)
  修饰  Shift 关  Caps 关  Ctrl 关
```

打补丁用 `.aup`（绑本机 EX3），打完先校验再交给 `update`：

```
$ aup p1.aup
  包     AUP1  ver 0x0101  build 8  体 16352 字节  CRC32 a5453616
  EX3    与本机一致，可安装
  CRC    通过（实算 a5453616，16352 字节）
```

也可以直接从网络取补丁，下载完先按 AUP1 逐项验，过了才落盘、才登记：

```
$ update fetch 10.0.2.2:9999/p1.aup
  下载 16380 字节，8 ms
  AUP       v1.1-p1  目标构建 8  body 16352 字节  CRC32 a5453616 通过
  构建绑定  EX3 5994491FACE5（与这台设备一致）
  已存盘    /upd-net.aup（16380 字节）
  已登记待应用：update apply 切槽
```

流程见 `docs/PATCH.md`。

## 包管理器体检

`pkg check` 一次给出三项结论：互斥组冲突、依赖缺口、版本格式异常。安装时
命中同组已装包会被拦下（`--force` 才先卸后装）：

```
$ pkg install glibc-devel
$ pkg install musl-dev
冲突：musl-dev 与已装的 glibc-devel 提供同一功能（同组 ["glibc-devel","musl-dev"]）
先 pkg remove glibc-devel，或 pkg install musl-dev --force 自动卸掉
```

完整表（含魔数与"支持到什么程度"）见 [docs/FORMATS.md](docs/FORMATS.md)；不认的格式也在那儿明说。

## 设置面板

"设置"窗口是桌面里唯一一个多页应用：左边导航七页，右边内容，全部状态只有 `PAGE` 与 `WALL` 两个全局，命中后改状态再重画。

| 关于 | 显示 | 权限 |
|---|---|---|
| ![about](docs/settings-about.png) | ![display](docs/settings-display.png) | ![perms](docs/settings-perms.png) |

- **关于**：设备名、型号、系统版本、内核版本（`update::CURRENT_VER`）、处理器、内存、已用页帧、已运行秒数、EX3、信任链结论、当前用户、文件系统。
- **显示**：五套壁纸色卡（深空 / 暮紫 / 松林 / 石墨 / 星芒金），点一下立刻换——静态层重缓存，顶栏与 dock 一起换色。
- **权限**：用户表（uid / rwx / 说明）+ 会话能力清单（读任意 / 写自己 / 改属主 / 挂载 / 关机），点一行切到那个用户。
- **用户**：三张账户卡（root / aster / guest），点卡走 `auth::su`。
- **空间**：有盘时 AsterFS 统计与用量条；无盘时内嵌镜像的内核大小与页帧占用。
- **更新**：离线通道，当前版本、上次检查，"检查更新"直接报"已是最新"。
- **电源**：关机（PSCI `SYSTEM_OFF`，画完最后一屏再掉电）/ 重启（`SYSTEM_RESET`，回到引导器）。

底是真玻璃：`frosted_rect` 在窗口层里按 6 px 一格、每格 5 点采样**壁纸层**取平均，再按 alpha 232 与窗口底色混合（采样读壁纸层而不是屏幕，才不会把窗口底下上次的旧内容糊进来），四角 `frosted_corners` 切掉回填壁纸原色。最大化后七页按新宽高重排，收起进 dock 再点回来。

## DL 锁 / Extreme / 测试激活

三层，各管一层（细节见 [docs/security-dl.md](docs/security-dl.md)）：

![dl](docs/dl-demo.png)

- **DL 锁（Device Lock）**：默认上锁。`peek / poke / fmt / mkfs / 刷写` 全拒，Extreme 也开不了。解锁靠签名：`tools/aster-unlock.py unlock` 出 `dl-unlock.sig`（消息绑本机 EX3）→ `dl unlock` 过 RSA-2048 验签；旧的 16 位派生码已删除（SEC-001）。重启一律回到锁定。
- **Extreme**：等同安卓 root，提示符 `$`→`#`，能读写内核内存、刷固件。DL 解锁后 `ex` 开，`ex off` 或 `dl lock` 收回（`dl lock` 顺手把 Extreme 关掉）。
- **测试模式**：`dev` 给随机 6 位编号（`dev new` 换号），开发者签这个号 `tools/aster-unlock.py test --id <编号>` → `dev activate` 验签激活。签名绑编号，换号即失效；旧的三层 HMAC 链已删除（SEC-002）。

已经验证能跑的部分

| 能力 | 状态 | 验证方式 |
| --- | --- | --- |
| 引导器上电接管（EL1，MMU off） | 通过 | `make run`，串口打印 ASTER BOOT |
| 三级校验 AVP（完整性 / 真实性 / 链绑定） | 通过 | 启动日志三级 PASS |
| 镜像被改一个字节 → 拒绝启动 | 通过 | 篡改 offset 0x131f4 后进入底层模式 |
| **引导器自带 virtio-blk + AsterFS 只读**（C，不复用内核代码） | 通过 | 串口 `[DISK] virtio-blk 就绪 16384 扇区`、`[AFS] AsterFS 挂上 2047 块`、根目录逐项列出 |
| **引导器从盘加载内核**：`kernel.0..n` 分段拼接 | 通过 | `make run-disk`，日志 `[BOOT] 从磁盘镜像启动`，内核侧 EX3 复算一致 |
| **信任根上盘**：期望值取盘上 `manifest.txt` | 通过 | `make test-diskboot`；翻掉 `kernel.0` 一个字节 → `L1 FAIL` → `REJECTED` |
| **ELF64 加载器**：按 PT_LOAD 的 p_flags 分页（W^X），最多 8 段 | 通过 | `make test-elf`，盘上真 ELF 两段/三段都装进代码页+数据页，bss 清零，29 KiB 文件读全，EL0 跑完回 shell |
| **按需补页 + VMA**（P4-2）：数据 128 KiB / 栈 64 KiB 按需长，代码仍 1 页 | 通过 | `make test-fault`，两次 EL0 缺页被无感补齐；`elfbss` 12 KiB .bss 跨 4 页 |
| **用户指针查实映射**：VMA 内但没补页的地址 → EFAULT | 通过 | `load unmap` 传未映射地址给 write，返回 -14 而不是内核 panic |
| **每任务内核栈**（8 KiB，`NEXT_SP` + 汇编切栈） | 通过 | 两任务交替跑 30 轮无异常；`reset` 把栈还回页帧池（固定 784 页） |
| **阻塞态 + sleep**（syscall 1000） | 通过 | `slp`：两任务各 sleep 30 ms × 3 轮严格轮流，一个睡另一个独占 CPU |
| **fork + COW**（syscall 220，共享页 + 引用计数） | 通过 | `cow`：父写触发拆页，父读 9、子仍读 1；fork 后 `frame::shared_pages()` 非零 |
| **execve**（syscall 221，原地换程序） | 通过 | `execd`：先打印 EXEC-BEFORE，execve("hello") 后同一 pid 打印 TASK | 
| **wait + 僵尸**（syscall 260） | 通过 | `waitz`：子 sleep 后 exit(7)，父 wait 阻塞→唤醒→回收，打印 WAIT-7-OK |
| **优先级调度 + 时间片 + 老化** | 通过 | `sched` 显示 prio/slice/切换/抢占；片内不切换，片尽必切 |
| **异常计数与中断屏蔽** | 通过 | `sched` 显示 SVC/IRQ/补页/故障杀任务/内核崩溃计数 |
| **线程 clone**（syscall 222，共享页表 + 独立栈 + TLS） | 通过 | `thrd`：两线程各写自己栈与 TPIDR_EL0，共享计数变 2，join 各拿 3 |
| **AsterLibc**（原创 C 库，静态链接） | 通过 | `libc`：printf 格式化、slab malloc 复用、string、pthread 两线程，末行 LIBC-OK |

AsterLibc 单独成的包：`make dist-libc` → `dist/asterlibc-0.1.0.tar.gz`（头文件 + 预编译 `.a` + 源码 + 示例 + 一键构建脚本）。
| **关机 / 重启**：PSCI SYSTEM_OFF / SYSTEM_RESET | 通过 | 串口 `reboot` 后重新走一遍引导器；桌面关机画完最后一屏再掉电 |
| **毛玻璃窗口底**：层内 5 点粗粒采样 + 底色混合 | 通过 | 采样读壁纸层，窗口底透出真壁纸与光晕，不再有旧窗口的糊影 |
| **设置面板**（7 页：关于 / 显示 / 权限 / 用户 / 空间 / 更新 / 电源） | 通过 | 截图 `docs/settings-about.png`、`docs/settings-display.png`、`docs/settings-perms.png`；导航点选切页，关于页直接显示内核版本与 EX3 |
| **壁纸五套即时切换**（深空 / 暮紫 / 松林 / 石墨 / 星芒金） | 通过 | 显示页点色卡，静态层重缓存 + 整桌重贴，顶栏与 dock 一起换色 |
| **窗口最大化 / 收起 / 还原** | 通过 | 标题栏三圆点；最大化后内容按新宽高重排，点 dock 格可还原 |
| **从小窗口点进设置改用户**（`auth::su`） | 通过 | 用户页点 guest 卡，标"当前"随之移动 |
| **DL 锁**（Device Lock，默认上锁） | 通过 | `dl` 显示锁定；`dl unlock <刷机软件码>` 后 `ex` 才可用；`dl lock` 重新上锁 |
| **Extreme 等同安卓 root** | 通过 | 锁定态 `ex` 被拒；解锁后 `peek 0x40200000` 读到内核首条指令 `0x9100003f580001c1` |
| **测试模式签名激活** | 通过 | `dev` 随机编号 → `tools/aster-unlock.py test --id` → `dev activate`；`dev new` 换号后旧签名失效 |
| 底层模式 Recovery Shell | 通过 | 3 秒窗口按 `B` 进入 |
| AFP 串口刷写（长度 + MAC + 数据） | 通过 | 刷写后 `FLASH OK trusted=1`，可从暂存区启动 |
| 内核接管、banner、命令行 | 通过 | `aster>` 提示符，`help/info/hash/mmu` 可用 |
| MMU 开启（恒等映射，1 GiB 块） | 通过 | `mmu` 命令显示"已开启"，开启后系统不崩 |
| 异常向量表 + 现场打印 | 通过 | 故意触发 FP 陷阱时能打印 ESR/ELR/FAR |
| 内核侧独立复算摘要（链式校验） | 通过 | `hash` 命令输出与引导器一致 |
| **EX3 原创校验值**（内核与引导器各持一份） | 通过 | `ex3` 命令；混搭镜像时内核自己拒绝接管 |
| **用户态 EL0**：独立代码页 + 栈，切特权级执行 | 通过 | `run` 命令，串口打印 "Aster 用户态已启动 (EL0)" |
| **SVC 系统调用**：write / exit / getpid | 通过 | 用户程序打印 3 段文本、退出码 7 正确带回内核 |
| **页表级隔离**：EL0 打不开内核与外设 | 通过 | `runf` 故意读 0x4020_0000 → Data Abort(低 EL) 被捕获 |
| **用户指针校验**：syscall 参数不能反手打穿内核 | 通过 | `write` 的 buf 必须落在用户页内，否则 EFAULT |
| **寄存器清零**：进 EL0 前不留内核残留 | 通过 | `enter_user` 里 `x0..x30` 全清 |
| **定时器抢占调度**：2 ms 时间片、双任务轮转 | 通过 | `run` 两个任务交替输出；`runp` 纯计算任务期间另一任务照常跑完 |
| **GICv2 + PPI 30** 中断通路 | 通过 | `run` 的切换计数随运行时长增长 |
| **Extreme 权限**（等同安卓 root：`ex` 开启，`peek/poke` 读写内核 RAM） | 通过 | 提示符 `$`→`#`，`peek 0x40200000` 读到内核首条指令 |
| **AsterDisk 磁盘格式** + virtio-blk 驱动 | 通过 | `make run-disk` 后 `fmt` 格式化，重启 `disk` 回读 CRC 一致 |
| **界面视觉体系**：JetBrains Mono + Inter 双层字体、中性色板、线性图标、悬停/选中态 | 通过 | 截图；`make test-gfx` 断言颜色与布局 |
| **AsterFS v0 文件系统**：`mkfs / ls / cat / wr / df` | 通过 | 写 `cn.txt` 中文内容，重启后 `ls` `cat` 原样读回 |
| **ramfb framebuffer**（fw_cfg DMA 配置 1024×768 XRGB8888） | 通过 | `make test-gfx` 三项断言 |
| **图形界面**：卡片面板、中英文点阵混排、实时状态 | 通过 | `make shot` 生成 `build/screen.png` |
| **VNC 远程画面** | 通过 | `make run-gfx`，远端握手返回 `RFB 003.008` |
| **串口 TCP 远程终端** | 通过 | 连 4444 端口发 `info`，收到完整系统信息 |
| **桌面式界面**：顶栏 / 图标列 / 终端窗口 / 任务栏 | 通过 | `make shot` → `docs/screenshot.png` |
| **键盘输入**（virtio-input，EL1 驱动） | 通过 | QEMU `sendkey` 注入 `help`，桌面终端打印帮助 |
| **内核网络栈**（virtio-net + ARP/ICMP/TCP + HTTP） | 通过 | `make test-net`：宿主 `curl` 拿到 `200` 与 2983 字节页面 |
| **页帧分配器**（位图，128 MiB / 32768 页） | 通过 | `make test`：每个任务独占 6 页（代码 / guard / 数据 / 栈 + 3 张表）；开机后全池 780/32768 |
| **每任务独立地址空间**（同 VA 不同 PA） | 通过 | `iso` 命令：两个任务写同一地址，各自读回自己的值 |
| **浮点/NEON 上下文**（q0–q31 + FPSR/FPCR 随任务切换） | 通过 | `fp` 命令：两任务各持一个 d0，被抢占后不串 |
| **W^X**（用户代码页只读可执行） | 通过 | `wx` 命令：EL0 写代码页 → Data Abort(低 EL)，FAR 落在 0x4440_0xxx |
| **sched_yield**（任务主动让出） | 通过 | `yield` 命令：两任务每打一行就让出，输出严格交替 Y1 Y2 |
| **抗锯齿界面** | 通过 | 灰度字模 + 覆盖率圆角 + 三层投影，全屏重绘仍在 60 ms 节流内 |
| 树莓派 4/5 镜像 | 仅构建通过 | `make rpi4` 产出 `kernel8.img`；**内存属性映射与 GIC 地址未适配，真机不可用** |

## 明确还没做的

- **抢占调度的粒度**：只有"每 2 ms 轮转"，没有优先级、没有阻塞/唤醒、没有每任务独立内核栈
- **切换不省 TLB**：没有启用 ASID，每次换任务都 `tlbi vmalle1is` 刷全表，任务多了会变慢
- **没有按需分页与栈自动增长**：页在创建时就全部分配，栈固定一页
- **网络只到 HTTP 的最小集**：没有重传、没有滑动窗口、没有 UDP/DNS、没有 TLS；一次只能可靠地服务单条连接
- **只有键盘，没有鼠标**：界面能用键盘操作，但窗口还拖不动、点不了
- **界面是"单窗口桌面"**：有任务栏和图标，但没有真正的窗口管理器、没有多窗口叠加
- **终端输出是共享的**：串口和屏幕显示同一份内容，还没有多终端/多会话
- **文件系统 / 驱动框架**：都没有
- **APK 与 EXE 兼容层**：只有路线设计，没有实现（见路线图）
- 树莓派真机：只做了板级地址适配和镜像产出，没在硬件上跑过

这一版的目标是把"系统骨架 + 可信启动"这条线打通，而不是假装已经是个能日常使用的操作系统。

---

## 桌面、键盘与网络

```bash
make run-gfx     # VNC 画面 :5901，串口终端 :4444（键盘此时还不可用，需带 virtio-keyboard）
make run-net     # 带网卡 + 键盘 + 桌面：浏览器开 http://127.0.0.1:18088/
make test-net    # 端到端断言：宿主 curl 必须拿到 200
make img         # 生成 8 MiB 磁盘镜像（AsterDisk + AsterFS，用户程序打进去）
make test-fs     # 从盘加载：load hello 真的读盘、EL0 跑起来、跑完回 shell
make shot        # 掉一张 PNG 到 build/screen.png
```

桌面布局（1024×768）：顶栏放系统名与 EX3 短指纹；左侧四个图标（终端 / 系统 / 网络 / 关于，目前是入口占位）；主窗口是终端，内容与串口输出完全一致；底栏有开始按钮、运行中程序、磁盘/键盘/网络三个状态灯、运行时长。

键盘走 `virtio-keyboard-device`（virtio-mmio，DeviceID 18）：一条 eventq，8 个 8 字节事件缓冲循环使用，Linux 键码表翻成 ASCII，Shift/CapsLock 生效，退格与回车照常。字符进 128 字节环，shell 的读行循环优先取键盘、其次取串口。

网络走 `virtio-net-device`（DeviceID 1）。**注意**：QEMU 的 virtio-mmio 默认 `force-legacy=1`，在这台 6.2 上 legacy 队列写进 `QueuePFN` 后设备并不真正激活（DRIVER_OK 认了、used ring 永不推进），所以启动一律带 `-global virtio-mmio.force-legacy=false` 走 modern（version=2）。差这一个参数，现象就是"驱动初始化全对、宿主 curl 超时、收发帧 0/0"。

协议栈是自研的：ARP（开机先喊三声让 slirp 记住我们的 MAC，否则它没有目的地址可填）、ICMP echo、TCP 三次握手/序号/ACK/关闭、HTTP/1.1 响应，页面是编译进镜像的中文 HTML。

`pkg install <名> <url>` 走的就是这条栈：先按 ASEPKG1 规范验包体再落盘。

```bash
net                                        # 设备/MAC/IP/DNS/收发帧/连接数/网关 MAC
dhcp                                       # DISCOVER → OFFER → REQUEST → ACK
pkg install git 10.0.2.2:9999/git.ase      # 网络拉包：验魔数/头长/body_len/CRC32/包名
pkg info git                               # 已装时读盘上真头，报真实版本与体长
```

坏包只报原因不落盘：`包体校验不过：包体 CRC32 不符（不落盘）`。连续拉两次也没问题——源端口每次换一个，不会被服务端 TIME_WAIT 的旧四元组挡住。

### 浏览器：表格排版（v1.0.8）

`kernel/src/html.rs` 里表格不走"逐字折行"，而是先攒完 `<table>` 再一次排版：

- `<tr>` 换行、`<th>`/`<td>` 换格，格子里的内联标签一律只取文字，`<br>` 当空格；
- `</table>` 时按每列最宽内容定列宽（上限 18 个半角位），总宽超过 76 就循环削最宽列、保底 3；
- 每行输出 kind 10（正文）/ 11（表头），`web.rs` 给表头压一条细线、正文用略亮的灰；
- 列宽按"半角=1、汉字=2"计算，而位图字体正好是 8px / 16px，分隔符因此落在同一像素列（`make test` 用结构断言核对：6 行分隔符位置必须完全相同）。

命令侧：`web` 会打印 `表格 : N 张 · M 行 × 最多 K 列`；`web text` 把整页按 `[kind] 内容` 打到串口，没有显示器也能核对排版。

### 浏览器：地址栏能打字（P6-5b）

dock 第四格「网页」一点，浏览器就铺满桌面可用区（`fb::toggle_max`），像电脑上的样子：

- 点地址栏进入编辑态，当前地址**整条选中**（铺一层蓝底），第一下输入就覆盖，不用先删
- 敲 `10.0.2.2:9999/test.html` 或 `http://host:port/path`，回车 `open_addr` 打开；Esc 取消、退格删字
- 页内链接点一下就跳，地址栏跟着换，`< 后退` 按历史栈回上一页
- 键位路由在 `shell::read_line` 里改：焦点在浏览器（`fb::focus()==3`）且地址栏编辑时，键盘环与串口的字符都先进 `web::key`，不会漏成一条 shell 命令

### TLS 基础件（P6-3a）

`https` 要的不是一个 URL 前缀，是一整套密码学原语。这一版先把"底子"立起来，并且能一条命令自检：

```bash
tls        # RSA-2048/SHA-256 验签 通过 · AES-128-CBC 向量 通过 · PRF 向量 通过
tls cert   # 解析内嵌测试证书链：CN / 有效期 / SAN / CA→leaf 链式验签
```

- **RSA**：`kernel/src/bigint.rs` 自写 2048 位大整数（64 limb），x^65537 mod n 走 16 次平方 + 1 次乘。验签按 PKCS#1 v1.5 + SHA-256 的 DigestInfo 严格比对（`00 01 FF…FF 00 || 30 31 …`）。
- **AES**：`kernel/c/aes128.c` 实现 AES-128-CBC 解密 + PKCS#7 去填充。放在 C 侧是为了能在宿主用 gcc 直接对 NIST 向量验证，不必反复烧镜像。
- 两条向量都在 `kernel/src/tls_vec.rs` 里（RSA 由宿主 openssl 生成，AES 是带填充的真实记录），自检命令跑的就是它们。
- **证书**：`kernel/src/der.rs` 读 DER 结构，`kernel/src/x509.rs` 取 tbs 原文 / issuer / subject / RSA 公钥 / 有效期 / SAN，并用签发者公钥验 tbs 的 SHA-256。`tls cert` 实测「CA→leaf 通过 · leaf 自签按预期拒绝」。
- **PRF**：TLS 1.2 的 `P_SHA256(secret, label + seed)` 已实现并有离线向量。

握手、证书 DER 解析、PRF、证书链与主机名校验是下一阶段（`docs/TLS.md` 有完整拆解）。

---

## 图形与远程

**P6-7：GPU 走 PCI + virtio-pci，虚拟机里也能进桌面**

以前内核只认 virtio-mmio（QEMU `virt` 的 `-device virtio-gpu-device`）。真实虚拟机给的是 **PCI 形态**的 `virtio-gpu-pci`（device id `0x1050`），内核根本枚举不到，于是就"只有串口、没有画面"。

这一刀补上了完整的 PCI 通路（`kernel/src/virtio_pci.rs`）：
- 从 DTB 里读 `pci-host-ecam-generic` 的 `reg` 拿到 ECAM 真实基址（QEMU 开 highmem 时在 `0x4010_0000_00`，超出内核 0–4 GiB 的常驻映射，`mmu::map_high_device` 现挂页表，否则第一次读配置空间就是 `ESR=0x96000010` 的同步外部中止）；
- 扫 bus0 找 `vendor 0x1af4` 的显示设备，扫 capability 链拿 common / notify / device 三段窗口；
- `-kernel` 直启没有固件分配 BAR（实测 BAR 全 0，写寄存器全落到地址 0、设备直接拒绝 `FEATURES_OK`），所以自己按 size 从 `0x1000_0000` 切窗口写进 BAR 并打开 memory decode；
- 协商 `VIRTIO_F_VERSION_1`（bit32，modern PCI 强制项），队列内存仍复用 `virtio.rs` 的 `Queue`，notify 走 notify cfg。

实测 `-device virtio-gpu-pci`：`[GPU-PCI] BAR4 <- 0x10000000 size=0x4000 64bit` → `[GPU] 走 virtio-pci 通道` → 1024×768 桌面正常上屏（`docs/qemu-gpu-pci.png`），`make test` 49 项 PASS / 0 FAIL。

Aster 的图形不走 PCI 显卡：QEMU 的 `virt` 机器提供 **ramfb**——一块由 `fw_cfg` 配置的线性帧缓冲，内核只要把自己的内存地址和分辨率写进 `fw_cfg` 的 `etc/ramfb` 条目，QEMU 就把那块内存当屏幕显示。

```bash
make run-gfx          # 画面走 VNC 5901，命令行走 TCP 4444
make shot             # 不开客户端，直接抓一张 build/screen.png
make test-gfx         # 断言 framebuffer 起来 + 界面画出来 + 截图 1024x768
```

启动后：

- 画面：VNC 客户端连 `<本机IP>:5901`（手机装个 VNC Viewer 也能看）
- 终端：`nc <本机IP> 4444`，和串口里是同一个命令行
- 界面上是按 `gfx` 重绘的状态面板：EX3 指纹、内核大小、MMU 层级、任务数、切换次数、运行时长、时间片

`fw_cfg` 这一层踩了几个坑，都写进了 [docs/architecture.md](docs/architecture.md) §10：selector 要预反转字节序、文件目录的 key 是 `0x0019` 而不是 `0x0022`、8 字节 MMIO 读写容易和多字段结构错位（最后改成 DMA 整块搬运）、ramfb 配置字段要大端。

---

## 架构

```
  上电 / 复位
      │
      ▼
 ┌─────────────────────────────────────────────────────────┐
 │  ASTER BOOT（C + AArch64 汇编，约 12 KiB）               │
 │                                                         │
 │  1. start.S：设栈、清 bss、放行 FP/SIMD、保存 DTB         │
 │  2. 串口初始化（PL011）                                   │
 │  3. AVP 三级校验内嵌内核镜像                              │
 │       L1 SHA-256      完整性                             │
 │       L2 HMAC-SHA256  真实性（密钥只在这里）               │
 │       L3 HMAC(BOOT_ID‖"|CHAIN|"‖EX3‖L2)  链绑定          │
 │  4. 校验通过 → 3 秒菜单（按 B 进底层模式）                 │
 │     校验失败 → 强制进底层模式，绝不放行                     │
 │  5. 逐字节载入内核到 0x4020_0000，清 cache，跳 EL1          │
 └─────────────────────────────────────────────────────────┘
      │  x0 = struct aster_bootinfo（含引导器算出的摘要）
      ▼
 ┌─────────────────────────────────────────────────────────┐
 │  ASTER KERNEL（Rust no_std + C，约 28 KiB）              │
 │                                                         │
 │  boot.S  设栈、放行 FP、清 bss                            │
 │  chain_check  用 C 侧 SHA-256 独立复算，与 bootinfo 比对   │
 │  mmu.rs  L1/L2/L3 三级页表，内核页 EL1-only、用户页 EL0    │
 │  exceptions.rs  16 项向量表 + SVC 入口 + EL0 故障处理      │
 │  task.rs  装载用户程序、切 EL0、回收退出码                │
 │  shell.rs  命令行（run / runf 触发用户态）                 │
│  term.rs   屏幕终端缓冲（串口输出同步进桌面窗口）          │
│  input.rs  virtio-input 键盘驱动                           │
│  net.rs    virtio-net + ARP/ICMP/TCP + HTTP                │
 └─────────────────────────────────────────────────────────┘
```

内存布局（QEMU virt，512 MiB）：

```
0x0000_0000  外设区（PL011 在 0x0900_0000，GIC 在 0x0800_0000）
0x4000_0000  RAM 起始
0x4008_0000  引导器载入地址
0x4008_3000  内嵌内核镜像（.payload 段）
0x4020_0000  内核运行地址
0x4410_0000  AFP 刷写暂存区（8 MiB 上限）
0x4440_0000  用户代码页（4 KiB，EL0 可执行、不可写）
0x4440_1000  用户 guard 页（不映射，越界立刻 fault）
0x4440_2000  用户数据 VMA 起点（128 KiB，EL0 可读写、不可执行，按需补页）
0x444E_0000  用户栈 VMA 下限（向下长 64 KiB）
0x444E_F000  用户栈初始页
0x444F_0000  用户栈顶（SP）
```

树莓派 4/5（`make rpi4`）：引导器 0x80000、内核 0x200000、PL011 0xFE20_1000。

---

## 目录

```
aster-os/
├── boot/            引导器：start.S、uart、sha256、verify(AVP)、flash(AFP)、shell、main
├── kernel/          内核：Rust 主体 + c/ 下 C 侧支持代码
│   ├── src/          main.rs / uart.rs / mmu.rs / exceptions.rs / sched.rs / task.rs / shell.rs /
│                     fb.rs / font.rs / term.rs / ui.rs / input.rs / net.rs / virtio.rs / boot.S
│   │                 ex3.rs（构建时生成，内嵌 EX3）
│   └── c/            aster_c.c、sha256.c（与引导器同一份实现）
├── user/            用户态程序（独立扁平二进制，链接到 0x4440_0000）
│   ├── hello.S      系统调用演示：write / getpid / 一次非法调用 / exit(7)
│   └── fault.S      越权演示：从 EL0 读内核地址，验证 MMU 隔离
├── tools/            aster-sign.py（密钥/EX3/签名）、afp-flash.py（主机端刷写）、test-afp.py（刷写回归）
├── docs/             架构、校验链、路线图
└── Makefile          一条命令走完 内核→签名→引导器→运行
```

---

## 构建与运行

依赖：`aarch64-none-elf-gcc`（或 `gcc-aarch64-linux-gnu`）、`qemu-system-aarch64`、Rust + `aarch64-unknown-none` 目标、`make`、`python3`、`git`。制作 SD 镜像还需要 `dosfstools`、`mtools`、`xz` 和 `curl`/`wget`；发行打包额外建议安装 `qemu-utils`、`zstd`、`pv`、`socat`、`pigz`、`jq`、`parted`、`fdisk`、`ntfs-3g`、`udisks2` 和 `python3-pil`。

```bash
# Debian/Ubuntu 一次性准备（交叉编译器也可使用项目已验证的 aarch64-none-elf 工具链）
sudo apt install build-essential git python3 python3-pil qemu-system-arm qemu-utils \
  gcc-aarch64-linux-gnu dosfstools mtools xz-utils zstd curl wget zip unzip \
  genisoimage xorriso pv socat pigz jq parted fdisk ntfs-3g udisks2
rustup target add aarch64-unknown-none

# QEMU virt 纯串口启动（无磁盘，适合快速看内核日志）
make run

# QEMU virt 桌面 + AsterFS 磁盘：VNC 127.0.0.1:5902，串口 TCP 127.0.0.1:4455
make run-disk

# 带网卡和 VNC 的桌面会话：VNC 127.0.0.1:5901，串口 TCP 127.0.0.1:4444
make run-gfx

# QEMU raspi3b + 1GiB MBR/FAT32/AsterFS SD 镜像，串口直接交互
make run-rpi3

# 非交互冒烟测试（内核接管 / EX3 / EL0 / 文件系统 / 网络等）
make test

# 生成树莓派真机 SD 镜像：build/aster-sdcard.img
make sdcard

# 一键出 ISO / SD / virt IMG / ELF / Termux / 源码 / SDK
make dist VER=1.0.8
```

x86 主机构建 ARM64 时默认使用 TCG 软件模拟；ARM64 主机且存在 `/dev/kvm` 时可执行 `QEMU_ACCEL=kvm make run` 启用 KVM。`make run-rpi3` 会先构建 `build/aster-sdcard.img`，再用 QEMU `raspi3b` 启动；串口终端里输入 `help` 查看命令，退出 QEMU 用 `Ctrl+A X`。`make run-disk` 的图形界面通过 VNC 查看，串口用 `nc 127.0.0.1 4455` 连接。

### 下载发行包后怎么运行

```bash
# Linux / macOS 云端 ELF 包
tar xzf aster-1.0.8-linux.tar.gz
cd aster-elf
sh run.sh

# Android Termux
unzip aster-1.0.8-termux.zip
cd aster-elf
sh termux-run.sh
# 然后用 VNC Viewer 连接 127.0.0.1:5901

# 树莓派 SD 镜像（先确认 /dev/sdX 是目标卡，写错设备会覆盖磁盘）
sudo python3 tools/flash_pi.py \
  --image aster-os-1.0.8-sdcard.img.xz \
  --device /dev/sdX --yes --verify
```

发行包内的 `run.sh` 会优先使用 KVM（仅 ARM64 主机），否则自动启用 QEMU TCG 多线程参数；Termux 脚本默认走 TCG 并把串口日志写到 `/sdcard/aster.log`。

### 星语跨平台工具链

```bash
# Linux / macOS
tar xzf aster-xing-1.0.8-linux.tar.gz
cd aster-xing-1.0.8
./xing run examples/hello.xn
./xing check examples/syntax.xn
./xing edit examples/hello.xn

# Windows：解压 aster-os-1.0.8-windows-xing.zip 后
xing.bat run examples\hello.xn
xing-editor.bat examples\hello.xn

# Termux：解压 aster-xing-1.0.8-termux.zip 后
sh termux-xing.sh run examples/hello.xn
```

星语编译器 `xingc` 负责生成 Aster 原生 `.asp`；`xingrun` 是跨平台解释器；`xing_editor.py` 是图形编写器。词法目录见 `docs/XING-LEXICON.md`，平台边界见 `docs/PLATFORM.md`。

首次构建会自动生成引导密钥 `boot/keys/boot.key` 和 EX3 构建随机数 `boot/keys/ex3.nonce`（都**不会**提交到仓库），并据此生成 `boot/ex3.h` 与 `kernel/src/ex3.rs`。

内核产物用自定义后缀 **`.ast`**（`build/aster-kernel.ast`），是 Aster 自己的裸机镜像格式，不会和常见的 `.bin`/`.img` 混淆。

一次构建的顺序是固定的，`make` 已经排好：

```
user/*.S（交叉汇编 + 链接到 0x44400000）→ 扁平 bin → 被 build.rs 嵌进内核
gen-ex3（生成 EX3）→ cargo 编内核(.ast) → aster-sign（出 manifest.h + build/manifest.txt）
                  → mkafs 把 .ast 切成 kernel.0..n、连 manifest.txt 一起写进盘
                  → 交叉 gcc 编引导器（可内嵌 .ast，也可不内嵌只从盘读）→ 链接
```

## 怎么调试

```bash
# 引导器打印全部串口内容
qemu-system-aarch64 -M virt -cpu cortex-a72 -m 512M -nographic -kernel build/aster-boot.elf

# 串口挂 unix socket（刷写、自动化测试用）
make run-sock
python3 tools/afp-flash.py build/aster-kernel.ast --sock /tmp/aster.sock
python3 tools/test-afp.py                       # 完整刷写回归（需先 make run-sock）
```

---

## 校验链设计

三层都通过才放行，任一层失败都会停在底层模式：

1. **L1 完整性** `SHA-256(payload)`，防止镜像被截断或改字节
2. **L2 真实性** `HMAC-SHA256(K, payload)`，K 只存在于引导器只读区和构建机
3. **L3 链绑定** `HMAC-SHA256(K, "ASTER-BOOT-ARM64-V1" ‖ "|CHAIN|" ‖ EX3 ‖ L2)`，把引导器版本、EX3 和镜像指纹绑死

内核再独立算一遍 `SHA-256` 并与引导器传来的摘要比对，形成第二道关。

### EX3 —— 原创校验值

EX3（Aster Exclusive Identifier v3）是本系统给每次构建打的原创身份值：

```
EX3 = HMAC-SHA256(K, BOOT_ID ‖ "EX3" ‖ build_id ‖ nonce)
```

- 32 字节，显示为 `EX3-8F2A1C7D-3B9E4421` 这种指纹
- 由只有本机持有的 K 派生，内核**拿不到 K，只能比对、无法伪造**
- 引导器在 AVP 里算一份，内核在自己的 `.aster` 镜像里嵌一份，两边必须完全一致才允许内核接管
- 换了内核（来自另一次构建）而引导器不变 → **AVP 三层全过，内核照样自己拒绝**

这就是 EX3 的独立价值：它不依赖引导器的判断，内核用自己嵌的那份做最后确认。实测记录见 [docs/verify-chain.md](docs/verify-chain.md)。

> 注意：这是**共享密钥**（HMAC）方案，适合"设备自己可信"的场景。要防的是"外部改镜像"。如果要做成"第三方可以验证但无法伪造"的发布签名，需要换成非对称签名（Ed25519），那是阶段三的事。

细节见 [docs/verify-chain.md](docs/verify-chain.md)。

---

## 许可

MIT，见 [LICENSE](LICENSE)。所有代码为本项目原创，密码学实现（SHA-256 / HMAC-SHA256）也是自己实现，没有引用外部库。

- TLS 1.2：`ECDHE_RSA_AES128_GCM_SHA256`（P-256 + AES-GCM），RSA/AES-CBC 兜底。
- `.xui` 声明式 UI 语言：`tools/xui.py` 编译成 C，和星语同一个发行包。

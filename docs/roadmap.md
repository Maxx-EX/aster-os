# Aster 星芒 — 完整路线图

从零到 v1.0 的全部阶段。每个阶段写清 **目标 / 任务 / 验收 / 风险**，任务带编号，可直接当 issue 用。

> 记号：完成 / 进行中 / 部分完成 / 未开始
> 版本号只表示"阶段内的一个可用快照"，不表示功能完整度。

---

## 总览

| 阶段 | 主题 | 版本 | 状态 | 产出 |
|---|---|---|---|---|
| 一 | 启动与信任根 | v0.1–v0.2 | 完成 | `boot/`、AVP 三级校验、EX3、AFP 刷写、底层 shell |
| 二 | 内核基础 | v0.3–v0.5 | 进行中 | 内核、MMU/EL0/调度、图形、键盘、网络 |
| 2.5 | 界面精修 | v0.6 | 进行中 | 抗锯齿渲染、圆角与投影、鼠标、窗口管理 |
| 三 | 存储与文件系统 | v0.6.5–v0.7 | 进行中 | virtio-blk、AsterFS、VFS、从盘加载内核与程序 |
| 四 | 进程与用户态生态 | v0.7 | 未开始 | ELF 加载器、fork/exec、AsterLibc、动态链接 |
| 五 | 桌面成熟 | v0.8 | 未开始 | 鼠标、窗口管理、应用框架、内置应用 |
| 六 | 网络应用 | v0.8.5 | 进行中 | DNS、TLS、HTTP、浏览器、包管理 |
| 七 | 跑 APK | v0.9 | 未开始 | DEX 解释器、JNI、资源、装包、沙箱 |
| 八 | 转译跑 EXE | v0.9.5 | 未开始 | PE 加载、Win32 翻译层、x86→ARM64 转译 |
| 九 | 真机与发布 | v1.0 | 未开始 | 树莓派 4、安装镜像、硬件信任根、CI、发行 |

---

## 阶段一：启动与信任根 完成

已交付（`8225c5f` → `7032840`）。

- **P1-1** 完成 两级启动：`boot/`（C + AArch64 汇编，约 12 KiB）与内核分离，引导器先行、内核后接
- **P1-2** 完成 自研 SHA-256 / HMAC-SHA256（`boot/sha256.c`），零第三方依赖
- **P1-3** 完成 AVP 三级校验：L1 完整性、L2 真实性、L3 链绑定（含 EX3）
- **P1-4** 完成 EX3 原创校验值：`HMAC(K, BOOT_ID ‖ "EX3" ‖ build_id ‖ nonce)`，内核常量时间复算，不一致即 `wfe` 停机
- **P1-5** 完成 底层 Recovery 模式（`boot/shell.c`）：`verify / hash / ex3 / flash / boot / dump`
- **P1-6** 完成 AFP 串口刷写（`boot/flash.c` + `tools/afp-flash.py`），分块校验 + 重传
- **P1-7** 完成 混搭实测：换内核保引导器 → L1/L2/L3 全 PASS，内核 `EX3 ... FAIL` 拒绝接管

**验收**：`make test` 中 L1/L2/L3/EX3 断言全 PASS；`tools/test-afp.py` 刷写往返一致。

---

## 阶段二：内核基础 完成（v0.3–v0.5，已收口）

| # | 任务 | 状态 | 说明 |
|---|---|---|---|
| 1 | EL0 用户态 | 完成 | 用户程序链接 `0x4440_0000` / `0x4460_0000`，由 `build.rs` 内嵌 |
| 2 | SVC 系统调用 | 完成 | 64 write / 93 exit / 172 getpid，`ESR.EC=0x15` 分流 |
| 3 | 页表权限隔离 | 完成 | 内核页 `AP=00`，用户代码 `AP=01 UXN=0`、栈 `AP=01 UXN=1`，guard 页不映射 |
| 4 | 每任务独立 TTBR0 | 完成 | 一任务 6 页（L1/L2/L3 + code + guard + data/stack），同 VA 不同 PA，`iso` 证明不串 |
| 5 | 页帧分配器 | 完成 | 位图管 128 MiB / 32768 页，池 0x4800_0000..0x5000_0000，分配即清零 |
| 6 | 抢占调度 | 完成 | GICv2 PPI 30 + CNTP，2 ms 片，34 字陷阱帧，round-robin |
| 7 | 系统调用扩展 | 部分完成 | 缺 `read / brk / mmap / open / close / clock / yield` |
| 8 | 图形输出 | 完成 | fw_cfg DMA + ramfb，1024×768 XRGB8888，自研绘图原语与字模 |
| 9 | 远程访问 | 完成 | VNC :1 + 串口 TCP :4444 + monitor socket 截屏 |
| 10 | 输入设备（键盘） | 完成 | virtio-input，eventq 8 缓冲，Linux 键码→ASCII，Shift/CapsLock |
| 11 | 网络栈 | 完成 | virtio-net（modern 队列）+ 自研 ARP/ICMP/TCP + HTTP，宿主 `curl` 200 |
| 12 | FP/NEON 上下文 | 完成 | 陷阱帧 272 → 800 字节，存 q0–q31 + FPSR/FPCR；`fp` 命令证明不串 |
| 13 | W^X（用户侧） | 完成 | 代码页 `AP=0b11 + UXN=0` 只读可执行；`wx` 命令证明写不进去 |
| 14 | 每任务内核栈 | 完成 | `Task.kstack_top` 指向每任务 2 页内核栈，切任务时换 SP_EL1，退出/被杀时还池 |
| 15 | **多核启动（SMP）** | 未开始 | PSCI `CPU_ON` 拉起其余核，每核独立栈与 GIC 重定向 |
| 16 | 内核 panic 屏 | 未开始 | 内核异常别直接 `wfe`，落到可读的崩溃页并能重启 |

**验收（阶段二收口）**
- `make test` 扩到 10 项：原 7 项 + 页帧分配 + 地址空间隔离 + 浮点上下文不串
- 两个任务各跑浮点，结果互不污染
- 任务写自己的代码页被 MMU 拦下

**风险**：#4 与 #5 必须一起做；#12 要加宽陷阱帧（272 → 784 字节），会牵动调度器与用户态入口。


---

## 阶段 2.5：界面精修（v0.6）进行中

目标：从"能看"到"耐看"。全程软件渲染，没有 GPU、没有合成器，所有效果都要靠逐个像素算出来。

| # | 任务 | 状态 | 做法与验收 |
|---|---|---|---|
| UI-1 | 灰度字模 | 完成 | 4-bit alpha 字模（ASCII 8×16=64 B/字，汉字 16×16=128 B/字），绘制时按 alpha 混合。字表按源码自动提取，当前 1011 汉字、约 126 KiB |
| UI-2 | 圆角与抗锯齿 | 完成 | 角落按覆盖率混合，`isqrt` 整数开方（`f32::sqrt` 在 no_std 拿不到） |
| UI-3 | 柔和投影 | 完成 | 三层递减 alpha，只在窗口边缘外露出 |
| UI-4 | 壁纸与质感 | 完成 | 非线性竖直渐变 + 两团柔光；图标卡内高光/内暗边；标题栏高光带 |
| UI-5 | 配色与信息层级 | 完成 | 统一色板（底 `#0a1220` / 面板 `#121d29` / 强调 `#5cc8f5` / 成功 `#7ee787`），窗口底部状态行 |
| UI-6 | **鼠标** | 完成 | virtio-mouse（DeviceID 18 第二实例，EV_REL + EV_KEY），16×16 光标图层（存底-贴图-还原，移动不重绘桌面），点击环形队列，拖拽标题栏 |
| UI-7 | **窗口管理** | 完成 | 拖拽标题栏 + 脏矩形（静态层缓存 3 MiB，拖动只擦并集区域）；三窗口（终端/系统/网络）、Z 序、焦点、每窗口独立拖拽、侧栏开窗 |
| UI-9 | 时钟与权限提示 | 完成 | RTC(PL031) 读 UTC+8 显示到分钟、横幅一行化、提示符按 Extreme 权限在 `$`/`#` 切换 |
| BOARD-1 | 板级描述表 | 完成 | `kernel/src/board.rs` 收录 QEMU virt 与 RPi4，feature 选中；`make BOARD=rpi4 image` 可编译 |
| BOARD-2 | 树莓派启动路径 | 完成 | 内核改 8 MiB 基址、页表拆 RAM/device、页帧池按板取址；QEMU raspi3b 上完整启动到 shell |
| BOARD-3 | mailbox framebuffer | 完成 | property 通道 8 + 五个 tag + 总线/物理地址判定；拿到 1024×768 并读回校验一致 |
| BOARD-4 | EMMC（SDHCI） | 🟡 | QEMU raspi3b 已验证 CMD17 单块读、SDSC 字节地址/SDHC 块地址、CSD 容量解析、MBR p2 与 AsterFS 挂载；真机 SDHCI/SDIO 未验 |
| BOARD-5 | USB HID（DWC2） | 🟡 | 主机模式 + 端口复位 + 标准枚举 + HID boot 报告 + 注入 `input` 已落地；轮询未挂定时器，真机未验 |
| NAT-1 | XCE 原生程序格式 | 完成 | 28 字节头（魔数/版本/入口/长度/CRC32/栈）+ `tools/mkxce.py`；`xce run` 装载新地址空间、切 EL0、SVC exit 回 shell，已实拍 |
| SEC-1 | Device Lock（DL） | 完成 | 引导器与内核两侧默认锁定；解锁码 = EX3 末 8 位；`flash`/`peek`/`poke`/`fmt`/`mkfs` 全部走门 |
| UPD-1 | 更新包与 A/B 槽 | 🟡 | AUP 头（CRC + EX3 绑定 12 字节）+ `update check/stage/apply/rollback` 状态机 + `boot.conf` 槽记录；引导器读盘启动待 BOARD-6 |
| BOARD-6 | 引导器块设备 + 裸槽 | 未开始 | 引导器自带 virtio-blk/EMMC 读、disk 上开 2 MiB 裸槽、按 `boot.conf` 选 A/B、失败自动回 A |
| PKG-1 | SD 卡镜像 | 完成 | `make sdcard` 生成 1024 MiB MBR 双分区镜像：64 MiB FAT32 boot + 959 MiB AsterFS；`flash_pi.py` 提供 CLI/GUI、压缩镜像、回读校验 |
| DEV-1 | 开发者模式 | 完成 | 关于页版本号连点 7 次解锁设置内监视导航；桌面侧栏「任务」可直接打开任务管理器，`devmode.cfg` 持久化，详见 `docs/DEV_MODE.md` |
| UI-9 | 交互可测 | 完成 | `sim move/click/drag` 内核内注入，与真实事件同一状态机；拖拽、置顶、侧栏开窗均已实拍验证 |
| UI-8 | 过渡与反馈 | 完成 部分 | 窗口淡入淡出（alpha 逐帧）、悬停变亮、按钮按下态、光标闪烁、托盘图标动效 |

**验收**
- 目视：桌面截图与上一版对比，文字边缘无锯齿、窗口有圆角与投影
- 性能：1024×768 全屏重绘 < 30 ms（QEMU TCG 下），VNC 观看不明显卡顿
- `make test-gfx` 三项不变；新增 `make test-ui`：monitor `sendkey` 注入鼠标点击，断言焦点切换
- 窗口三色点已接：红点关闭、黄点收起、绿点最大化/还原（`close3.png` 为关掉系统窗后的帧）

**风险**
- 软件渲染的填充率是真瓶颈：圆角+投影+文字都是 alpha 混合，像素写次数比原来高 3–5 倍。缓解：脏矩形重绘（只重画变化区域）、壁纸缓存成离屏位图、窗口内容双缓冲
- 鼠标事件队列只有 8 个缓冲，快速拖动会丢事件；要改成环形队列 + 每帧批量取出

---

## 阶段三：存储与文件系统（v0.6.5–v0.7）

目标两件事，按风险拆成 A、B 两个里程碑：

- **A（内核侧，低风险）**：内核从磁盘读文件，用户程序不再内嵌，`load` 命令直接从盘加载并运行
- **B（引导器侧，高风险）**：引导器自己从磁盘读内核镜像，`kernel.ast` 不再由 `-kernel` 塞进去

### A. 内核侧的磁盘栈

| # | 任务 | 要点 |
|---|---|---|
| AF-1 完成 | 磁盘镜像格式 `AsterDisk` | 512 B 扇区；扇区 0 放磁盘头（magic `ADSK` + 版本 + 分区数 + CRC32），扇区 1 放分区表（4 项，每项 起始 LBA / 扇区数 / 类型 / 名字 16 B）。分区 0 固定为 AsterFS。生成工具 `tools/mkdisk.py` |
| AF-2 完成 | virtio-blk 驱动（Rust） | DeviceID 2，复用 `virtio.rs` 的 modern 队列；一次请求三段：请求头（16 B：类型/保留/sector/数据长度）+ 数据 + 状态字节。读走只读请求（类型 0），写走类型 1 |
| AF-3 完成 | **AsterFS v0** | 4 KiB 块；块 0 超级块（`AFS1` magic + 块大小 + 块数 + inode 数 + 根 inode + CRC32）；块 1..N inode 表（每 inode 64 B：类型/大小/直接块指针 12 个/时间）；位图块；数据块。**目录项就是 inode 里的 `名字→inode` 列表**，不做 B 树 |
| AF-4 | 块缓存 | 32 个 4 KiB 缓冲 + LRU，读命中直接返回，写标脏，`sync` 刷盘。内存从页帧池要（`alloc_pages`） |
| AF-5 完成 | VFS 薄层 | 16 槽 fd 表（0/1/2 留标准流）、路径逐段解析。只读打开不再整文件搬运：`read` 按偏移走 `afs::read_at` 从块缓存取，文件多大都不占内存（README 19 KiB 全文可行）；`readdir` 目录句柄（32 字节/项 ino/typ/namelen/name）；`lseek` SEEK_SET/CUR/END。**仍待做**：每任务一份 fd 表 |
| AF-6 完成 | syscall 接上 | 56 openat（含目录 → 目录句柄）、57 close、61 readdir、62 lseek、63 read、64 write、80 fstat（64 字节 8×u64：size/ino/mode/typ/uid/gid/mtime/首块） |
| AF-7 完成 | shell 命令 | `ls / cat / load / sync / df` 全部到位。`load <名字>` 把盘上程序读进新地址空间并跑起来，跑完自动回 shell |
| AF-8 完成 | 用户程序脱离内嵌 | 新增 `tools/mkafs.py`：主机侧直接写 AsterDisk 头 + AsterFS 根目录，`build/user/*.bin` 由 `make img` 打进镜像。`task::pick()` 先读盘、盘上没有才退回内嵌副本，`run / runp / runf / iso / fp / wx / yield / load` 全部走磁盘；串口会打印「程序来源：磁盘 xxx」。`make test-fs` 7 项断言把这条链路钉住 |

### B. 引导器从盘加载内核

| # | 任务 | 要点 |
|---|---|---|
| AF-9 完成 | boot 的 virtio-blk（C） | `boot/blk.c` 独立实现 MMIO 探测 + modern 队列（32 槽扫描、只认 version 2、QMAX 内取 8 个描述符、三段描述符 16 B 头 / 数据 / 1 B 状态），只读。串口打 `[DISK] virtio-blk 就绪 16384 扇区 / 8 MiB` |
| AF-10 完成 | boot 的 AsterFS 只读解析（C） | `boot/afsro.c`：磁盘头 / 分区表 / 超级块三处 CRC 校验、inode 表加载、目录遍历、整文件读。因为 AsterFS v0 单文件上限 10 个直接块（40 KiB），内核按 `kernel.0..n` 分段存放，引导器顺序读到不存在为止拼进 `0x40200000`。`mkafs.py` 新增 `split:kernel=...` 做切片 |
| AF-11 完成 | 信任根演进 | `aster-sign.py sign` 同时写 `boot/manifest.h`（编译期）与 `build/manifest.txt`（随镜像上盘）。引导器读盘上 `manifest.txt` 拿 `sha256 / mac / chain / size`，用 `avp_check_with()` 比对 —— `AVP L1/L2/L3` 逻辑没变，只是期望值来源从 `.rodata` 变成磁盘。盘上没有清单才退回内嵌值（老路径仍可跑） |
| AF-13 完成 | DL 锁 / Extreme / 测试激活 | `kernel/src/dl.rs`：DL 锁默认上锁；**v1.0.11 起走 RSA-2048 签名授权**——解锁 `M = "ASTER-DL-UNLOCK-V2|"‖EX3`，测试激活 `M = "ASTER-DL-TEST-V2|"‖EX3‖id`，内核只嵌公钥（`kernel/src/dlkey.rs`），私钥在开发机 `keys/dl-unlock.pem`；旧的 16 位派生码与三层 HMAC 链已删除（SEC-001/002 实测可复现）。Extreme 等同安卓 root，DL 锁定态下 `ex` 直接拒 |
| SEC-003 | 引导信任根改非对称 | `boot/manifest.h` 的 `ASTER_BOOT_KEY` 是对称密钥、编在引导器里，持有发行二进制即可伪造清单；清单也无版本号。计划：引导器内置 RSA 公钥（C 侧模幂）+ 清单单调版本号 + OTA 降级拒绝 |
| SEC-004 | 网络栈恶意包测试集 | `kernel/src/net.rs` 1466 行自研栈，virtio 环形队列有 51 处 `unsafe` 裸指针；要先有恶意包集（超长选项、分片重叠、零窗口、畸形 TCP 头）与模糊测试，再谈"审过" |
| SEC-005 完成 | 每任务 fd 表 | v1.0.11：`vfs::Fd` 加 `owner`，SVC 入口 `set_caller(sched::current_id())`，read/write/close/lseek/readdir/meta_of 全过归属校验；残余是 16 槽仍全局配额，后续把 fd 表挂到 `Space` |
| UI-1 | Aster Aurora 视觉与交互 | 报告 B 的 P0/P1：深空背景 `#0B1020`、居中悬浮 Dock、顶栏 32–36px、圆角 14px、Inter/Noto CJK/JetBrains Mono、140–260ms 动效；交互加半屏吸附 / 四分屏 / Alt+Tab / 控制中心 / 通知中心 / 多工作区 |
| AF-12 完成 | `make run-disk` | 新增 `boot-disk` 目标生成不内嵌内核的引导器（91 KB，`__payload_start == __payload_end`）；`run-disk` 去掉 `-kernel`，改用 `-device loader,file=build/aster-boot-disk.elf,cpu-num=0`，引导器基址换成 `0x40180000` 让开 QEMU 自带的 1 MiB DTB 区 |
| AF-13 | 挂载校验与只读修复 | 超级块 CRC 不符 → 只读模式 + 打印差异，不自动"修复"（先保证不写坏） |
| AF-13 | 挂载校验与只读修复 | 超级块 CRC 不符 → 只读模式 + 打印差异，不自动"修复"（先保证不写坏） |

**验收**
- A：`make test-fs` —— 建文件 → 写 1 MiB → 卸载重挂 → 逐字节一致；中断 QEMU 后重挂不崩
- A：启动日志里 `kernel` 与六个用户程序全部来自磁盘（`load` 出来的程序能跑）
- B：`make run-disk` 屏幕上仍显示同一 EX3 指纹，`AVP L1/L2/L3` 全 PASS，但内核来源是磁盘
- B：把 `kernel.ast` 换成一个改过的镜像，引导器必须拒绝（`hash mismatch`）—— 已由 `make test-diskboot` 钉住（`tools/tamper.py` 翻掉 `kernel.0` 一个字节 → `L1 FAIL` → `REJECTED`）

**为什么分 A、B**
A 只碰内核，出错最多是"读不出来"，回退一行代码就能恢复内嵌；B 碰的是引导器和信任根，一旦校验逻辑写错就是"整机起不来"，必须放在 A 稳定之后。

**时间**：A 约 2 周（每天 1–2 小时），B 约 2 周。

**风险**
- virtio-blk 和 virtio-net 共用 MMIO 扫描逻辑，容易和设备排序打架（现在设备是倒序挂到 slot 31），要按 DeviceID 而不是槽位找设备
- AsterFS 一旦写进镜像就是"事实标准"，布局必须在 `docs/asterfs.md` 写死再动手，中途改布局要重新生成所有镜像
- 从盘加载内核后，`build.rs` 里那套内嵌流程要保留成 `--features embedded` 备选，否则树莓派（SD 卡启动）路径会断

---

## 阶段四：进程与用户态生态（v0.7）

目标：用户程序从文件系统加载；有真正的进程、地址空间、C 库。

| # | 任务 | 要点 |
|---|---|---|
| P4-1 完成 | ELF64 加载器 | `kernel/src/elf.rs` 解析 ELF64/AArch64（EXEC 或 DYN）、遍历 PT_LOAD；`mmu::load_elf` 按 p_flags 分页：PF_X 的段进 `0x4440_0000`（EL0 只读可执行），可写的段进 `0x4440_2000`（可写不可执行），bss 清零，入口必须在代码段里。`elf <名字>` 从盘读 ELF 装载；`make test-elf` 6 项断言（两段解析、bss 清零、EL0 跑起来、退出码、扁平 bin 被拒） |
| P4-2 完成 | 地址空间对象 | 每个任务独立 TTBR0（已有）+ VMA + 按需映射。用户段布局重排为 code `0x44400000`(1 页) / guard / data `0x44402000..0x44422000`(128 KiB) / stack `0x444E0000..0x444F0000`(向下 64 KiB)；`mmu::load_elf` 数据段按 `p_memsz` 多页分配并清零；`mmu::fault` + `sched::fault_in_current_space` 接管 EL0 Data Abort `EC=0x24`，落在 VMA 内就补页重执行、VMA 外照旧杀任务；`drop_space` 扫 L3 释放全部页。`make test-fault`（连续两次缺页无感补齐）、`make test-elf` 的 `elfbss`（12 KiB .bss 跨 4 页）全过 |
| P4-3 完成 | `fork / exec / wait` | **COW**：`mmu::clone_space` 只复制三张页表，用户页引用计数 +1 后父子共享，可写页双边降级成只读并打软件位 bit55（COW）；EL0 写触发 permission fault，`mmu::fault` 拆页（引用计数 1 时原地解锁，否则复制一页再放手）；`frame` 加每页 `REF`（u8×32768），`free` 减到 0 才还池。**fork** syscall 220：子拿父的陷阱帧、x0 清 0。**execve** 221：按名字从盘（读不到回退内嵌表）重装，换地址空间/重置全部寄存器，pid 不变。**wait** 260 + 僵尸：子退出标 `Zombie` 保留退出码并唤醒 wait 中的父，父回收后清槽；wait 无子跑着时把 ELR 退 4 字节重放 syscall 实现真阻塞。`make test` 断言 COW-P-OK / COW-C-OK / WAIT-7-OK / EXEC-BEFORE |
| P4-4 完成 | 线程与 `clone` | syscall 222 `clone(entry, arg, sp, tls)`：**不复制页表**，线程借 leader 的 TTBR0，只给 8 KiB 内核栈 + 独立用户栈 + 独立 `TPIDR_EL0`；内核侧 `thread/tgid` 标记，切换时写 `tpidr_el0`；join 复用 `wait`（线程退出成僵尸给 clone 它的线程）；**leader 退出把所有同组线程标 Dead 再 drop 空间**（否则线程会跑在一张已释放的页表上）；`sched` 增线程/join/共享页计数。`make test` 断言 THREADS-2-OK / SHARED-MEM-OK / THREAD-A / THREAD-B，且 THREAD-X-BAD 为 0 |
| P4-5 完成 | **AsterLibc** | `libc/` 独立目录：`sys.h`（Aster 自己的 syscall 包装）、`printf`（`%d %u %x %p %s %c` + 宽度/零填充）、slab `malloc`（8 档 + 大块 first-fit，堆从 `__heap_start` 长到 `DATA_MAX`，靠内核 data VMA 补页）、`string.h` 全套、`pthread_create/join/self`（TCB 写 `TPIDR_EL0`，栈从堆 malloc 16 KiB）。`start.S` 约定 `main()` 返回值即退出码；`aster_user.ld` 把代码放 `0x44400000`、数据放 `0x44402000`，两段 `PT_LOAD`。demo 走真 ELF（`load_elf`），打印 `PRINTF-OK / HEAP-OK / STR-OK / PTHREAD-OK / LIBC-OK`；`make dist-libc` 出 `dist/asterlibc-0.1.0.tar.gz`（含预编译 `.a`、头文件、源码、示例、构建脚本） |
| P4-6 完成 | 动态链接器 | `ld-aster.so`：内核只剩 1063 stage / 1064 map / 1068 protect，ELF 解析、delta、RELATIVE/GLOB_DAT/JUMP_SLOT、导出登记全在 EL0 里跑；四槽 + `dlclose`(1062) 回收；`dyn4` 断言 `EL0LINK-OK reloc=0/2 sq=6 magic=556677` |
| P4-7 完成 | 信号 | `kill`(129) 致命处置：128+sig 退出码、整组线程收、空间与内核栈还池、父 wait 回收；`klt` 断言 `KILL-OK 137`。信号表/自定义处理器留待后续 |
| P4-8 完成 | 时钟与随机 | `clock_gettime`(113)：PL031 秒 + monotonic_ns 亚秒；`getrandom`(278)：CNTPCT 抖动 + xorshift64*；`lt` 断言 `TIME-RND-OK` |
| P4-9 完成 | 用户态工具 / TTY | `kernel/src/tty.rs`：前台任务身份（`spawn_child(parent==0)` 接管键盘，exit/kill 让出），`read(0)` 从前台自己的字符环取字符（`-nographic` 串口经 uart FIFO 兜底）。`ash` 用户态 shell：`ash$` 提示符、回车解析、退格、内置 `exit/quit/help`，其余 `fork(220) + execve(221,name,args) + wait(260)`；`execve` 的 a1 参数串写进新空间 `DATA+0x1F000`（避开 `.bss` 与用户栈），x0/x1 由 SVC 出口交还 `start.S` 存 `__ast_args`。`ls`/`cat`/`echo` 与 ash 同源 AsterLibc |

**验收**
- `make test-proc`：`fork` 后父子各打印、`exec` 换程序、`wait` 拿到正确退出码
- 用户态 `ash` 里 `ls /` 并执行 `/bin/echo hello`
- 动态链接能加载带 `.so` 依赖的测试程序

**风险**：全项目最容易失控的一段。**顺序锁死**：静态链接单进程 → fork → 动态链接，任何一步不稳不往下走。

---

## 阶段五：桌面成熟（v0.8）

目标：从"一张图"变成能用的桌面——鼠标、多窗口、应用框架、内置应用。

| # | 任务 | 要点 |
|---|---|---|
| P5-1 完成 | virtio-mouse | DeviceID 18 第二个实例，`EV_REL` 位移 + `EV_KEY` 左键，软件光标独立图层 + 加速曲线；tablet 绝对坐标（EV_ABS 0..32767）也认，能力位 + 名字兜底判定 |
| P5-2 完成 | 窗口管理 | 四窗口 Z 序（`ZORD`/`FOCUS`）、标题栏拖拽、红黄绿三键（关/收起/最大化）、dock 格子唤回与最小化、点窗抬升；`raise`/`minimize_win`/`toggle_max` 一套 API |
| P5-3 完成 | 合成器 | virtio-gpu 2D 双缓冲（画完 `present` 一次推帧）+ 三层 `layer_*` 缓存（壁纸/窗口/光标），光标单独图层只搬自己那块像素；窗口区域 `layer_invalidate` 局部重绘 |
| P5-4 完成 | 控件库 | `kernel/src/widgets.rs`：主题 token（BG/CARD/LINE/TEXT/DIM/ACCENT/OK/WARN/R/PAD/ROW/LH）+ `button`（Idle/Hover/Down/Focus/Disabled 五态）、`toggle` 药丸开关、`input`（聚焦描边 + 闪烁光标）、`list`（选中条 + 行悬停 + 内嵌细滚动条）、`scrollbar`、`dialog`（阴影卡片 + 取消/确定）；落地页 = 设置第 8 页「控件」（`kernel/src/uilab.rs`，`lab` 命令直达）：点按钮计数、点输入框打字（`ui::handle_lab_keys` 路由键盘）、点行切换选中并带滚动、点轨道跳位、开关、模态对话框 |
| P5-5 完成 | 应用框架 | `kernel/src/appwin.rs`：一个独立 ELF 自己开窗（1070）、拿 64 页帧缓冲（1071，`0x44480000`，320×200）、`present`（1072）、轮询事件（1073，`{kind,a,b}` 三个 i32：1 键盘 / 2 点击 / 3 关闭）、关窗（1074）；内核按物理页缓存（`PAS[64]`）读用户帧，EL0 写帧、内核搬上屏；桌面上固定悬浮在右下 (636,366)，标题栏 26px + 关闭圆点，`appwin::compose` 画在最上层；app 前台时 `pump` 自己抽设备事件、把串口 `sim click X Y` 注入真实鼠标状态机，点击/按键都进 app 事件队列。示例 app：`user/appdemo.c`（迷你画板：渐变首屏 + 6 色板 + 点一下落 22×22 方块循环调色 + `a` 也能落块 + `q` 退出），shell `paint` 启动 |
| P5-6 完成 | 内置应用（第一轮） | ① **文件管理器** `user/afiles.c`：走应用框架独立开窗「文件 · AFS」，AFS 根目录 42 项（过滤 `kernel.N` 分段与 `.`/`..`），点行选中、`j/k` 翻行、滚动条跟随、底部 `N 项 · i/N · j/k · q 退` 状态栏；② **文字层** 1075 `win_text(x,y,s)` / 1076 `win_text_clear`，app 的界面文字由内核 UI 字体绘制（自带中文），最多 24 行；③ **系统监视** 设置第 9 页（`monitor` 命令）：运行时长、物理内存页条、文件数与 AFS 占用条、应用包数，数字全部来自 `frame::stats` / `afs::list` 实时读；④ **应用 SDK**：`tools/mkapp.py` 把 C 编译出的 ELF 裹成 `.asp` 包（32 字节头 `ASPA|ver1|off32|len32|title16`），`mkafs` 装进镜像，内核 `task::asp_slice` 解包后按普通 ELF 进 EL0；shell `apps` 列包（两遍扫描避开 AFS 缓存冲突）、`launch <名字>` 自动补 `.asp` 并支持前缀匹配；⑤ **示例程序** `user/helloapp.c`（240×150 小窗、渐变底、点击落彩色圆、内核文字层写标题）实测跑通；⑥ 应用窗口支持小于 320×200 的尺寸（`CW/CH` + 按 cw 算行跨）；⑦ `docs/SDK.md` 整理成「四步链路 + 六个窗口 syscall + 目录读取 + 包格式 + 运行」 |
| P5-6c 完成 | 包管理升级 | ① 索引仍由 `tools/mkpkg.py` 生成（310 包 / 11 类），`pkg` 一条命令就出全量：概览 + 分类分布 + 分页列表（22 行/页，14 页），`pkg list <页码>` / `pkg list <分类>` / `pkg list installed` / `pkg search` / `pkg info` / `pkg install`（真写 `/pkg-<name>.ase`，占位包体按名称 CRC 生成可变长内容，`ls` 立刻可见）/ `pkg remove`；② 设置第 10 页「包」变成能操作的界面：全部/已装两个 tab、分类按钮循环切换（11 类）、↑↓ 翻 12 行、滚动条、点一行就装/卸并给绿字回执，点击命中放在 `settings::pkg_click`；③ `shell::pkg_toggle/pkg_nth/pkg_hits/pkg_on` 是给 UI 的四个接口 |
| P5-6d 完成 | 应用窗终端 aterm | `user/aterm.c`（15400 B ELF，`aterm.asp`）：320×200 应用窗里的原生小 shell，自带行缓冲 + 10 行滚动输出 + `A>` 提示行，命令 `help/ls/cat/echo/mem/clear/exit` 全走内核接口（`openat`+`readdir`+`read`）。行距按 `font_ui::UI_H=16` 排成 17px，文字不再叠 |
| P5-6e 完成 | 格式清单 + UI 重构 | ① `kernel/src/formats.rs` 成唯一事实来源：**21 种格式 / 5 组**（磁盘 AFS/ADSK/IMG/ISO、可执行 ELF 静动态/XCE/DEX/APK、应用 ASP/AUP/ASE、图形 BMP/PNG/HTML、文本 UTF-8/zlib/gzip/tar/AFP/EX3），每条带魔数、读法、真实支持程度；shell `formats [词]` 一条命令全列，`docs/FORMATS.md` 给出完整表 + 显式「不认的格式」清单；② `kernel/src/theme.rs` 统一色板与控件（card / section / chip / tag / bar），设置页全部改用它，导航 11 项压到 36px 行高；③ 包页重做：三张数字卡（索引 310 / 已装 / 命中）、胶囊 tab、12 个分类 chips 一行排开、卡片行 + 已装/可装胶囊、页码 `n/31`；④ 新增设置第 11 页「格式」：分两页滚动、点击条目看魔数与说明；⑤ 依赖解析：`static DEPS` 73 条硬关系，`pkg deps <名>` 打依赖树，`pkg install` 递归先装依赖再落本体（实测 gtk4-dev 连带 14 个）；⑥ 落盘名超 23 字节的用 `前9字符~crc4.ase`（AFS 目录项 24 字节），13 个长名包不再写失败；⑦ aedit 重做：UTF-8 三字节组合输入（中文能连打）、按显示列宽算光标、13/14px 排版、状态栏分两段 |
| P5-6f 完成 | 包冲突检查 + 只读查询 + 格式过滤 | ① `pkg check`：6 组互斥提供者（`glibc-devel↔musl-dev`、`zlib-dev↔zlib-ng-dev`、`sqlite-dev↔sqlite3-dev↔libsqlite3-dev`、`libjpeg-dev↔libjpeg-turbo-dev`、`yaml-dev↔libyaml-dev`、`mysql-client-dev↔mariadb-dev↔libmysqlclient-dev`），安装前拦冲突并显示同组清单，`--force` 先卸后装；`check` 汇总冲突/依赖缺口/版本格式三项体检；② 版本比较 `vercmp` 按点分段补零 + 非数字段字典序兜底；③ 开机把格式表与包索引导出成 AFS 文本 `/formats.txt`、`/pkgs.txt`（幂等，已存在即跳过），aterm 新增 `formats` / `pkg <词>` 只读命令，分块读 + 跨块切行 + 关键词过滤 + 「命中 N · 显示 M」；④ 格式页加 6 个分组 chip（全部/磁盘/执行/应用/图形/文本），点一下只看该组；⑤ 包工具链独立成仓库 `Maxx-EX/aster-pkg`：三份字节级规范 + `pkgtool.py`（asp/ase/aup/inspect/verify/new）+ SDK 头 + 应用模板 |
| P5-6g 完成 | 桌面体验收尾（v1.0.4 已发布） | ① WiFi 桌面窗扩到 792×526，侧栏网络可扫描/选择热点、软键盘输入密码、显隐密码、连接/断开；修复键盘事件只整屏重绘但未失效网络层的问题，连接后关闭软键盘；右侧显示 virtio-net 有线状态与无线后端短诊断，QEMU 演示明确标注“仅界面状态，未真实联网”。② `tools/mkpkg.py` 占位体改为 `256 + crc32(name) % 384`，310 个 `.ase` 从固定 144 B 变为 352–735 B，`pkgidx.rs` 同步；设置包页增加大小列、短分类、表头与对齐命中区。③ `user/aedit.c` 扩到 640×420、24 行、72 列，鼠标点击按 UTF-8 显示宽度映射字节偏移并同时设置行列，事件批量排空、一次重绘，修复点击后无法切行与偶发卡死。QEMU 脚本验收 WiFi 密码/连接、包页列对齐、aedit 跨行输入；`make test` 49 PASS |
| P5-7 完成 | 输入驱动加固 + 更新包闭环 | ① virtio-input 键盘补全键码：方向键（103/108）、Delete、Home/End/PgUp/PgDn、左右 Ctrl，Ctrl+字母翻成控制字节（0x01–0x1A），方向键复用 shell 历史伪键 0x90/0x91；② 鼠标 `EV_REL REL_WHEEL` 接进 UI：设置包页滚 3 行、格式页整页翻，指针不在窗内不滚；③ `in` 诊断命令：键盘/鼠标事件数、光标、Shift/Caps/Ctrl、滚轮累计；④ `aup <文件>` 校验命令：魔数/版本/构建/长度/CRC32/EX3 前 12 字节，实测 `aup p1.aup` EX3 一致 + CRC 通过；⑤ 首个真实补丁 `dist/patch/p1.aup`（ver 0x0101 / build 8 / 16352 字节）由 aster-pkg 的 pkgtool 生成并打进镜像 |
| P5-6b 未开始 | 内置应用（续） | 文本编辑器（按行编辑 + 保存到 AFS）、终端桌面化（ash 进应用窗）、设置里的应用商店/包管理 |
| P5-7b 完成 | 图标集与窗口图标 | ① 新增 `tools/genicons.py`：只生成 `kernel/src/icons.rs`，不动字形表（字形仍归 genfont.py，避免改图标让整套字体跟着跳）；4 倍画布画线 → LANCZOS → 4bit，16 个 32×32 图标（info/display/shield/user/disk/update/power/widgets/monitor/package/doc/gear + terminal/cpu/wifi/globe），并导出 `IC_*` 索引常量；② `fb::draw_icon` 加整除块平均降采样，16/18px 小尺寸不再丢笔画；③ 设置 11 项导航左侧统一 18px 图标（选中偏蓝、未选灰），替掉原来的 4px 圆点；④ 四个窗口标题栏 20px 应用图标、dock 格子 16px 图标（图标+文字整组居中）；⑤ 回归 54 PASS / 0 FAIL |
| P5-7c | 中文字库按需加载 | 汉字（16×16，1064 字）目前编进内核；下一步做成盘上字库按需挂载 |
| P5-8 | 桌面服务 | 壁纸、任务栏配置、托盘、通知 |

**验收**
- 鼠标能拖窗口、点按钮触发动作
- 两窗口叠加遮挡区重绘正确（脏矩形测试）
- 终端 `ls` 与文件管理器显示一致

**风险**：光标与拖拽需要"输入事件队列 + 主循环"，会和现在阻塞式 `read_line` 冲突——P5-2 前必须先把 shell 改成非阻塞行编辑。

---

## 阶段六：网络应用（v0.8.5）

| # | 任务 | 要点 |
|---|---|---|
| P6-1 | 协议栈加固 | 重传、滑动窗口、乱序、校验和、`SOCK_STREAM` 抽象 |
| P6-2 | UDP + DNS | `A`/`AAAA` 查询、缓存、超时重试 |
| P6-3 | **TLS** | 引入可审计实现（BearSSL / mbedTLS 精简）或自研，证书链校验 |
| P6-3a | 完成 TLS 基础件 | 自研 `bigint.rs`（2048 位模幂 + PKCS#1 v1.5 SHA-256 验签）+ `kernel/c/aes128.c`（AES-128-CBC 解密 / PKCS#7）；`tls` 自检命令跑两组离线向量（宿主 openssl 签的 RSA 向量 + 带填充的 AES 记录），实测 98 ms。握手 / DER 证书 / PRF 是 P6-3b |
| P6-3b-1 | 完成 证书可读可信 | `der.rs`（TLV/时间/SAN）+ `x509.rs`（tbs 原文、issuer/subject、RSA 公钥、有效期、basicConstraints）+ `verify_by`（签发者公钥验 tbs 的 SHA-256）；`tls cert` 实测 CA→leaf 通过、leaf 自签按预期拒绝；踩到 signatureAlgorithm 是 SEQUENCE 不是 OID |
| P6-4 | HTTP 客户端 | GET/POST、分块、重定向、最小 Cookie |
| P6-5 | 完成 浏览器（内置） | 自研分词 + 块级排版 + 行内链接；`web` 命令、第四窗口/dock/侧栏、拖动滚动、真网络取页；不做 CSS/JS/图片 |
| P6-6 | 包管理雏形 | `aster-pkg`：网络拉 `.apkg`，校验签名后落盘安装（PKG-1/2 已落地：80 包索引、分类、搜索、安装落盘） |
| NET-2 | 完成 有线真的通了 | `-device virtio-net-device` 挂进 QEMU virt，MAC/IP/网关自配，自研 TCP 收包 → HTTP 服务器 `:80`；宿主 `curl 127.0.0.1:8088` 回 **HTTP 200** 与内核自写 HTML |
| NET-3 | 🚧 无线（WIFI-1） | 内核骨架已立：`board.emmc`、`sdhci.rs`（CAPABILITIES 探测/软复位/时钟/CMD/CMD5）、`wifi.rs`（后端+SIDO 探测+扫描接口+四步进度）。桌面网络窗已支持扫描热点、选择热点、软键盘输入密码、显隐密码、连接/断开和诊断面板；QEMU `wifi demo` 是明确标注的界面演示，QEMU virt 没有 802.11 硬件，不代表真实联网。QEMU SDHCI 数据读已通；BCM43438/SDIO/固件/WPA2 真机链路仍待上机验证 |
| TZ-1 | 完成 时区固定上海 | `rtc.rs` 编译期常量 `Asia/Shanghai +8`、无夏令时；`date` 带时区名，`tz` 命令自查 |
| PKG-1b | 完成 包管理器骨架 | `ASEPKG1` 索引（python3/gcc/git/gh）+ `pkg list/info/install/remove`；`install` 走 VFS 落 AsterFS，真包下载待 P6-4 |
| PERF-2 | 完成 阴影按需 | 投影四层 alpha 是最大开销；只在窗口位移/开关后 150 ms 内画，静态帧 38 ms → 16 ms |
| PERF-3 | 完成 壁纸惰性 + 终端行级 | 壁纸只在窗口动/键盘开合/分钟跳格时重擦；终端只补脏行。单窗口整桌 0 ms，三窗口 ~18 ms |
| PERF-4 | 完成 窗口离屏合成 | 每窗一块离屏层，按 z 序 blit 合成；三窗口 18–20 ms → **2 ms**，单窗 1 ms |
| PERF-5 | 完成 只贴脏矩形 | `REPAINT` 并集 + 裁剪贴回；静止帧 **0 ms**（零拷贝），打字帧 0 ms（只贴两行）；拖动补旧矩形 |
| PKG-2b | 完成 包生态 80 个 | 10 类（lang/build/vcs/net/edit/sys/db/media/sec/android）；`pkg list <类>`、`pkg search`、`pkg list installed`；索引表由脚本生成 |
| PKG-1c 完成 | 网络拉包 + 包体校验 | `pkg install <名> <url>` 现在是完整闭环：`fetch_url` 取字节 → 按 ASEPKG1 逐项验（魔数 / 头长 / `body_len` / 包体 CRC32 / 包名与索引一致）→ 全过才写盘，任一不过只打印原因、不落盘（实测把包体改一个字节：`包体校验不过：包体 CRC32 不符（不落盘）`）；`pkg info` 装过之后读盘上真头，显示真实版本与体长，不再报索引占位值；顺手修了连续两次下载必失败的老问题——客户端源端口原来写死 49152，服务端 TIME_WAIT 把第二个 SYN 丢掉，现在每次连接轮换源端口 |
| AF-14 完成 | 块层超时复位 | 慢机器（TCG / 云主机高负载）上 `virtio-blk` 请求按 5M 次自旋判超时，一次误判后旧描述符链还留在环里，used/avail 序号错位，之后每个请求都超时——表现是串口无限刷 `[BLK] 请求超时 lba=0`。现在超时改按真时间（1200 ms）判，超时立刻 `arm()` 整体复位设备（reset → ACK → DRIVER → FEATURES → 队列 → DRIVER_OK），失败才停用块层；日志前 3 次、之后每 64 次才打一行 |
| UPD-1 完成 | 网络补丁通道 | `update fetch <host:port/path>` 直接从 HTTP 取 `.aup`：下载 → 按 AUP1 验（魔数/版本/构建/body_size/CRC32/EX3）→ 写 `/upd-net.aup` → 登记待应用；任一项不过只报原因不落盘。实测 `p1.aup` 16380 字节 8 ms 取回，CRC 通过、EX3 一致、登记成功；下载缓冲从 16 KiB 提到 64 KiB（AUP 14 KiB 时旧上限会判「收满缓冲」），超限即拒绝而不是静默截断。`update apply` 仍只写槽标记，引导器按槽读盘属 BOARD-6 |
| NET-5 完成 | 端到端取包 | QEMU `-device virtio-net-device` + hostfwd 双通：宿主 `curl :18088` 拿 guest 内置页 200；guest `pkg install git 10.0.2.2:9999/git.ase` 从宿主 HTTP 拉 647 字节包、647 B/36 ms 落盘。截图 `docs/qemu-net.png` |
| NET-4 | 完成 DHCP + DNS | 手写 BOOTP/UDP：DISCOVER→OFFER→REQUEST→ACK 拿 10.0.2.15（1–2 ms）；DNS 查 A 记录（example.com 4 ms）；`web neverssl.com` 拉公网页面；跨网段按网关 MAC 转发 |

**验收**：DNS 解析正确；`https://` 页面能拉下来；TLS 拒绝过期证书。

**风险**：TLS 是安全敏感件，必须在 `docs/licenses.md` 写清引入来源与许可证。

---

## 阶段七：跑 APK（v0.9）

### APK-1 完成 容器读取
- APK-2 完成 DEFLATE 解压（stored / 固定 / 动态 Huffman，LZ77 回拷，128 KiB 缓冲）
- APK-3 完成 DEX 解析 + 最小解释器（const-string / invoke-static / return-void，手搓合法 DEX 跑通打印）
- APK-4 完成 解释器扩 opcode（算术 / 分支 / 比较，循环求和在 APK 里算出来）
- APK-5 完成 字段与对象（对象堆、iget/iput、new-instance、invoke-direct/virtual、move-result、递归调用栈）（已做）
- APK-6 完成 数组（`new-array` / `array-length` / `aget` / `aput`，数组堆 4 × 8 槽，越界报错；fixture 循环求和 30）
- APK-7 完成 静态字段与 StringBuilder（`sget`/`sput`、内核侧桥接 `append(String/I)`/`toString`、动态字符串槽；fixture 输出 `sum=30 hits=1`）
- APK-9 完成 画布桥接（自研 `Lcom/aster/Canvas;`：clear/setColor/drawRect/drawText，命令表 + 桌面重绘时叠加；`canvas on|off` 可收起）
- APK-16 完成 接口与虚分派（`invoke-interface` + `MethodRef.proto` + `code_by_sig` 双键匹配 + 实现类上溯 8 层）；fixture 两接口同名不同签名 → 4/9/4
- APK-15 完成 String 方法族（length/charAt/equals/concat/substring/indexOf/valueOf，动态字符串槽 16 × 128 字节）；`dex str` 串起 6 步验证
- APK-14 完成 数组接到页帧分配器（64 槽 × 连续页元素缓冲，`MAX_ELEMS=4096`）；`dex big` 跑 2048 元素 / 2 页；顺手记下 23x 的 A 是 8 位
- APK-13 完成 对象堆接到页帧分配器（4 KiB 页 / 63 槽 / 页链 + 尾指针，引用改 `0x1_0000+g`）、`App.arg()` 启动参数；顺手把 if 系列对齐规范、修 goto 单字与 `add-int/lit8` 源寄存器
- APK-12 完成 Activity 生命周期（`onCreate` 一次性、`onTouch(III)` 事件分发、`onDestroy`；合并事件队列，对象堆 32 / 数组 16×32 / 命令 128）
- APK-11 完成 驻留 app（`Main.frame()` 帧回调 30ms、down/move 双队列（`touchX`/`moveX`）、`static_values` 初值、`app start|stop|status|step`）
- APK-10 完成 画布点击回传（触摸环形队列、`screen_to_canvas`、`touchX`/`touchY`；fixture 输出 `touch hit`）
- APK-8 完成 继承与异常（方法解析沿 superclass 上溯、`invoke-super`、`throw` + try/catch handler 表 + `move-exception`，跨方法与同方法两种传播；fixture 输出 `7` / `caught xmethod` / `caught local`）

APK 是 zip，目录在文件尾的 EOCD。`kernel/src/zip.rs` 会倒扫 EOCD、遍历中央目录、按本地头重算数据偏移，把 stored 条目原样取出；deflate 条目明确报"需要 inflate"。内置 `assets/demo.apk` 做自检，`apk / apk dex / apk axml / apk cat <条目>` 四个命令能看到 `classes.dex` 的 `dex\n035` 魔数和 `AndroidManifest.xml` 的 AXML 头 `03 00 08 00`。**这是 DEX 解释器的前置：先能把 dex 取出来，才谈得上解析它。**

### APK 到底需要什么

APK 是 ZIP，里面：

```
AndroidManifest.xml   （二进制 AXML）
classes.dex           （Dalvik 字节码，可能多个）
resources.arsc        （资源表）
lib/arm64-v8a/*.so    （native 库，可选）
META-INF/             （签名）
```

| 依赖 | 是否必需 | 难度 |
|---|---|---|
| ZIP 解包 + AXML 解析 | 必需 | 低，自己做 |
| DEX 解析 | 必需 | 中，格式公开 |
| Dalvik 解释器 | 必需 | 中高，约 200 条指令 |
| 最小 bionic 兼容 libc | native 库才要 | 中 |
| ART / JNI / Binder / SurfaceFlinger | 看应用 | 极高 |

**路线 A（推荐）— 自研 `AsterDex` 解释器**

| # | 任务 | 要点 |
|---|---|---|
| P7-1 | DEX 解析 | 头、string/type/proto/method/class_def 表、`CodeItem` |
| P7-2 | 解释器 | Dalvik 指令子集（mov/invoke/if/field/new-instance/return） |
| P7-3 | 对象模型 | `Object/String/Class` 最小实现、字段布局、vtable |
| P7-4 | JNI 桥 | Java 方法 ↔ AsterLibc / syscall |
| P7-5 | 资源系统 | `resources.arsc` 解析 + 简版 layout（能画基本控件） |
| P7-6 | 安装 | 解包、校验、dex 落到 `/system/app/<pkg>/`、AXML 简版解析 |
| P7-7 | 沙箱与权限 | 按 manifest 授予文件/网络，越权拒绝 |
| P7-8 | 图形桥 | `Canvas`/`SurfaceView` 映射到 Aster 窗口 |

**路线 B（重）— 移植 ART**：需要 bionic、`libart`、`libc++`、`libziparchive`、`libunwind`……约为 A 的 5–10 倍工作量，且大量 Google 代码要逐项审许可证。第一版不追。

**路线 C（最轻）— 只跑无 UI 的 APK**：跳过资源与 Canvas，只支持纯计算/网络类小工具。

**验收（A 第一里程碑）**：装一个自制 30 行 Java 小 APK（一个按钮 + Toast），点击后弹窗；`make test-apk` 断言窗口出现。

**风险**：Android 生态重度依赖 framework 类，真机 APK 大概率跑不起来。**诚实目标**是"能跑我们自制的、指令子集内的 APK"，文档写清兼容边界。

---

## 阶段八：转译跑 EXE（v0.9.5）

### EXE 到底需要什么

Windows PE + x86-64 指令，在 ARM64 上必须过两关：

1. **指令关**：x86-64 → AArch64 翻译
2. **系统调用关**：Win32 API → 我们的 syscall

现实解法是 `Wine + FEX-Emu`。自研的合理拆法：

| # | 任务 | 要点 |
|---|---|---|
| P8-1 | PE/COFF 加载器 | DOS 头 → NT 头 → 节表，重定位、导入表、TLS 回调 |
| P8-2 | **x86-64 → ARM64 转译** | 静态二进制翻译（基本块缓存）+ 解释回退；先覆盖整数与 SSE2 子集 |
| P8-3 | Win32 翻译层 | `kernel32`/`user32`/`gdi32` 最小集：文件、进程、窗口、消息泵、GDI |
| P8-4 | 注册表与路径虚拟化 | 私有目录树，API 打到虚拟注册表 |
| P8-5 | 控制台程序先行 | 先让 CLI 工具跑起来 |
| P8-6 | GUI 程序 | 窗口类、消息泵映射到 Aster 窗口管理器 |
| P8-7 | 兼容性矩阵 | 每支持一个 API 记一行，做成表，不吹 |

**验收**：自制 `hello.exe`（MinGW/`WriteConsoleA`+`ExitProcess`）能打印并退出；自制 Win32 窗口程序能弹窗、按钮有响应；转译缓存命中率与速度记进 `docs/translation.md`。

**风险**：x86 指令集无穷，转译是长期工程。里程碑定为"能跑我们编的几个 exe"，不是"兼容 Office"。

---

## 阶段九：真机与发布（v1.0）

| # | 任务 | 要点 |
|---|---|---|
| P9-1 | 树莓派 4 启动 | 固件 `config.txt` + `kernel8.img`，串口 UART0 引脚 |
| P9-2 | BCM2711 适配 | GIC-400 地址、EMMC/SD 驱动、`mailbox` framebuffer |
| P9-3 | 安装镜像 | `aster-install.img`：引导器 + 内核 + AsterFS，可 `dd` 写 SD 卡 |
| P9-4 | 首次启动向导 | 语言、网络、本地账户（无云） |
| P9-5 | A/B 更新 | 双分区 + EX3 校验，失败自动回滚 |
| P9-6 | 硬件信任根 | 引导器自身签名、Ed25519 替换 HMAC 共享密钥、OTP 单调计数器防回滚 |
| P9-7 | CI | GitHub Actions：交叉编译 + `make test`/`test-gfx`/`test-net` + 产物归档 |
| P9-8 | 文档收口与发布 | 架构、AsterFS、ABI、贡献指南、许可证审计表；tag `v1.0` 附镜像与校验和 |

**验收**：树莓派 4 从 SD 卡启动进桌面，键鼠可用、能上网、能装一个自制 APK，`make test` 全绿。

---

## 时间线（单人、每周 10–15 小时）

| 周 | 内容 |
|---|---|
| 1–2 | 阶段二收口：页帧分配器 + 每任务页表 + FP 上下文 + W^X |
| 3–5 | 阶段三：virtio-blk、AsterFS、VFS、fsck |
| 6–10 | 阶段四：ELF 加载、fork/exec、AsterLibc、动态链接、ash |
| 11–14 | 阶段五：鼠标、窗口管理、控件、内置应用 |
| 15–17 | 阶段六：DNS、TLS、HTTP、浏览器子集 |
| 18–26 | 阶段七：DEX 解析、解释器、JNI、资源、装包 |
| 27–36 | 阶段八：PE 加载、转译、Win32 子集 |
| 37–42 | 阶段九：树莓派、镜像、CI、发布 |

> "一个人业余时间"的量级。有团队可压缩，但阶段七、八的本质工作量压不下去。

---

## 三条底线

1. **不基于任何现有内核**：内核代码全自写；用户态引入第三方（TLS、字体、压缩）必须在 `docs/licenses.md` 逐项登记。
2. **每步可验证**：阶段结束必须有 `make test-*`，没有断言的功能不算完成。
3. **诚实边界**：文档永远保留"明确还没做的"一节，不把"能跑一个自制 APK"写成"兼容安卓"。

---

## 当前位置

- 已完成：阶段一全部；阶段二 1/2/3/4/5/6/8/9/10/11/12/13；sched_yield(124)
- 内核源码版本常量当前为 **v1.0.6**，`v1.0.6` tag 与 GitHub Release 已发布；v1.0.6 扩展星语词法目录、跨平台解释器、图形编写器、XUI 布局控件和 Windows/Linux/Termux 发行资产，17 个上传文件包含 15 个发行资产与 2 份 SHA-256 清单，xmwx 与 xmwx-star 双官网已同步。`v1.0.5` 已发布并打通 QEMU SDHCI 数据读与 MBR/AsterFS 挂载，补全依赖安装、QEMU TCG 参数、ELF/Termux 启动脚本、完整 SDK 与独立星语包。阶段 2.5 与阶段三~七的已完成条目都记在下面：
  1. 完成 UI-1 灰度字模 / UI-2 圆角抗锯齿 / UI-3 投影 / UI-4 壁纸质感 / UI-5 配色与状态行
  2. UI-6 鼠标、UI-7 窗口管理（三窗 + z 序）已落地，下一步 UI-8 过渡动效
  3. 之后进阶段三 A（virtio-blk + AsterFS + 从盘加载用户程序），再进 B（引导器从盘加载内核）
- 阶段二遗留（不急，等需要时补）：#7 其余 syscall、#14 每任务内核栈、#15 SMP（#16 panic 屏已由 CRASH-1 收掉）
- 每次提交前跑：`make test && make test-gfx && make test-net`
- **UI-9 完成 GPU 真实呈现（virtio-gpu 2D + 整帧 flush）、终端置顶、屏幕软键盘、标题栏热区放大、输入回显上屏**：ramfb 撕裂（闪/空白）、z 序（点不着）、`uart::putc` 回显（打不了字）三个根因逐个收掉；`make test` 28 PASS
- **UI-10 完成 软键盘一键命令 chip + 历史键（UP/DN 伪键 0x90/0x91）**：手机上 `dex big` 从八次点击变成一次；`make test` 28 PASS
- **UI-11 完成 窗口三态闭环（关闭/最小化/最大化 + dock 任务栏格子 + 侧栏开关）、双缓冲（GPU 零拷贝挂载 3 MiB 后台帧缓冲）**：关掉的窗口能重开，最小化的能点回，最大化让出侧栏；`make test` 28 PASS
- **NET-2 完成 网络驱动真的通了**：`virtio-net` 从"未找到设备"到收到 DHCP 前就自配 10.0.2.15/24，自研 TCP 收 SYN → 回 HTTP 200 + 内核自写页面（`<title>Aster · 星芒</title>`）；QEMU 侧 `hostfwd=tcp::8088-:80`（8080 被宿主 caddy 占用）
- **PERF-2 完成 阴影按需**：`perf` 从 `整桌 38 壁纸 3 窗口 38` 降到 `整桌 16-17 壁纸 4 窗口 16`，2.3 倍；壁纸 4 ms 的整屏 memcpy 与窗口局部重绘仍是下一步
- **TZ-1 完成 时区固定上海**：`Asia/Shanghai (CST)`、`+8`、无夏令时写进 `rtc.rs` 常量，`date`/`tz` 双入口可查
- **PKG-1b 完成 包管理器骨架**：`ASEPKG1\0` 包格式 + 4 个索引项 + `list/info/install/remove`；`pkg install` 经 VFS 落到 AsterFS，真包还得等 HTTP 客户端
- **WIFI-1 未开始 无线未开工**：不假装有驱动，`wifi` 命令把四步路径和现状写在屏幕上；`make test` 现有 31 项断言
- **PKG-2b 完成 包生态扩到 80 个**：`tools/mkpkg.py` 改成"列表即索引"，直接生成 `kernel/src/pkgidx.rs`；`pkg list` 变分类概览（10 类），`pkg list lang` 看明细，`pkg search` 按名/描述/类搜，`pkg list installed` 只列已装
- **PERF-3 完成 壁纸惰性 + 终端行级增量**：壁纸只在窗口动、键盘开合、分钟跳格时重擦（`ask_wall`），终端只补脏行（`term::take_rows`）；关掉系统/网络窗后 `perf` 报 **整桌 0 ms / 壁纸 0 / 窗口 0**，三窗口 18 ms
- **PERF-4 完成**：三窗口 18 ms → 2 ms（每窗一块离屏层 + 按 z 序 blit，单窗仍走 1 ms 快速路径）；PERF-5 已把静止帧做到 0 ms
- **PKG-3 完成 真实包体**：`pkg install <名> <url>` 走 `net::fetch_url` 把包体从 HTTP 拉下来写进 AsterFS（144 字节 git.ase 远程装成功）；通用命令 `fetch <url> <名字>` 同时落地
- **AsterFS 多块 完成**：`write_file` 按 `NDIRECT=10` 循环写（单文件 4 KiB → 40 KiB），`vfs` 打开缓冲 4 KiB → 16 KiB；内置 4499 字节 logo 拉进磁盘实测
- **APK-23x 完成 核对完毕**：AOSP 格式表 `AA|op CC|BB` 说明 unit2 低字节是 vB、高字节是 vC，与内核读法一致；fixture `0x0201` 与 `[DEX] 30` 反证，之前的"字节序反了"疑点作废
- **WIFI-1 🚧 骨架**：`board.emmc` + `sdhci.rs`（探测/复位/时钟/CMD5）+ `wifi.rs`（后端/探测/扫描/四步进度）；QEMU 如实报"无控制器"
- **NET-4 完成 DHCP + DNS**：`net.rs` 补 UDP（`send_udp`/`handle_udp`），手写 BOOTP 跑 DISCOVER→OFFER→REQUEST→ACK（1–2 ms 拿到 10.0.2.15/网关/DNS），DNS 查 A 记录（4 ms），`web neverssl.com` 拉公网页面；顺带修了 TX 描述符从不 free_chain 的泄漏
- **P6-5 完成 内置浏览器**：`html.rs` 自研分词与块级排版（h1/h2/hr/列表/段落折行/行内链接），`web.rs` 页面状态 + 行到像素 + 滚动 + 命中；第四窗口「浏览器」、dock 第四格、侧栏"浏览"；`web` 系列命令；首页内置可离线开，`web 10.0.2.2:8000/home.html` 走真 TCP 拉取，点链接跳转、拖动滚动均已实测
- **P6-5+ 完成 图片解码落进浏览器**：`img.rs` 自解 BMP/PNG（RGBA 反滤波 + 复用 inflate），内置星芒徽标真画出来；表格、`https` 仍是下一刀
- **P6-7 完成 virtio-gpu 走 PCI**：`virtio_pci.rs` 自建 ECAM 枚举（DTB 取基址 + `mmu::map_high_device`）、capability 解析（common/notify/device）、自分配 BAR（`-kernel` 无固件，BAR 全 0）、协商 `VIRTIO_F_VERSION_1`；`-device virtio-gpu-pci` 实测 `BAR4 <- 0x10000000 / 0x4000` → 1024×768 桌面正常上屏（`docs/qemu-gpu-pci.png`），虚拟机里不再黑屏
- **P6-5b 完成 地址栏能打字、PC 模式**：点地址栏进入编辑态并**全选**当前地址（第一下输入就覆盖，和桌面浏览器一致），回车 `open_addr`、Esc 取消、退格删字、光标跟着走；`shell::read_line` 里加了字符路由——窗口焦点在浏览器且地址栏编辑时，`input` 与 UART 两条来源的字符都先给 `web::key`，不再漏进 shell；dock 点「网页」一开就铺满桌面可用区（`fb::is_max` + `toggle_max`）；实测 `10.0.2.2:9999/test.html` 手输回车出页面、页内点「第二页」跳 `page2.html`、地址栏跟着变、后退可回
- **IMG-1 完成 图片解码**：`kernel/src/img.rs` 自解 BMP(24/32bpp) 与 PNG(8bit RGB/RGBA，非隔行)，反滤波 Sub/Up/Average/Paeth，zlib 头剥掉复用 APK 的 `inflate`；三块大缓冲改由页帧分配器懒要，避开 `.bss` 撑爆导致的 `ADR_PREL_LO21` 超范围
- **SEC-1 完成 用户与权限**：`auth.rs` 用户表（root/aster/guest + useradd 到 8 个）、inode 上的 `mode`(+2) 与 `uid`(+56)、`afs::read_file`/`write_file` 与 `vfs::open` 三道门、`whoami/users/su/chmod/chown/ls -l`；切 root 要 EXTREME
- **SEC-2 完成**：组（gid 进 inode、`can` 认组位、`chgrp`）、目录权限（根 inode 0o755 + `list` 查读位）、`passwd` 落盘（mkfs 自动写、useradd 写回、开机加载）
- **PERF-5 完成 只贴脏矩形**：`REPAINT` 并集 + `blit_layer` 裁剪，静止帧 0 ms（零拷贝）、打字帧 0 ms（只贴两行）；窗口挪走补旧矩形、键盘开合显式整窗重画
- **SEC-3 完成 特殊权限位**：`chmod 0..7777`、`afs` 掩码 `& 0o7777`、`mode_str` 的 s/S/t/T、`has_special()`；没有 exec 语义所以 s 位还没"真的抬 uid"，ACL 留到 inode 布局改版

- **CRASH-1 完成 崩溃屏**：`kernel/src/crash.rs` 收口两条致命路径——Rust `panic_handler` 与 `exceptions::exception_report`（EL1 同步异常）。串口按 `{:#018x}` 打全寄存器再停机；有 framebuffer 时画一张 1024x768 的 `KERNEL PANIC` 屏：定宽寄存器区（SP/LR/ESR/FAR/SPSR/TTBR0）、`文件:行  原因` 的 NOTE 行、底部"串口已留下完整现场 · 复位后可再次开机"。用户态任务崩了仍走原来的"杀任务、内核继续"。`panic` 自检命令可在现场复现；`make test` 新增 4 条断言（统一上报 / 位置带出 / 寄存器完整 / ramfb 上真的画出 1024x768）

- **UI-13 完成 设置面板（七页 + 五套壁纸 + 真玻璃）**：`kernel/src/settings.rs` 把"系统"窗升级成 704×548 的设置面板，左导航七页（关于 / 显示 / 权限 / 用户 / 空间 / 更新 / 电源），状态只有 `PAGE`/`WALL` 两个全局，命中返回 `Act` 后 `layer_invalidate(1)` + 整桌重画；壁纸给出五套主题（深空 / 暮紫 / 松林 / 石墨 / 星芒金），点色卡 `recache_wall` + `ask_wall` + 整层失效，顶栏与 dock 一起换色；权限页补会话能力清单（读任意 / 写自己 / 改属主 / 挂载 / 关机），用户页点卡走 `auth::su`；空间页有盘读 AsterFS、无盘展示内嵌镜像内核大小与页帧占用；更新页离线"检查更新"；电源页两按钮直连 PSCI。修掉磨砂的老底子：`frosted_rect` 采样从屏幕改成**壁纸层**（`read_wall`），窗口底下上次的终端文字不再糊进玻璃；字表按源码自动补到 1011 字。窗口三键在设置面板上同样生效，最大化后七页按新宽高重排、收起进 dock 可点回。`make test` 59 PASS、`make test-fs` 11、`make test-gfx` 3、`make test-elf` 6、`make test-diskboot` 全过
- **UI-12 完成 桌面秩序与手感**：浏览窗改成默认收起（`WINS[3].open=false`），开局桌面只剩终端，点 dock「网页」或侧栏「浏览」才开；`dock_hit` 跳过 `win_state(i)==0` 的格子，关掉的窗口不再留隐形热区；侧栏第 4 个图标从 info 圆点换成地球（`tools/genfont.py` 加 globe 分支，前三个图标字节不变）；浏览器首开时 `url_str()` 为空就自动 `open_home()`，地址栏不再空白；系统窗 380×330、网络窗 372×216，body 首行提到 `TITLE_H+16`、行距 24，底部行不再被裁；滚动条换成 4px 淡轨 + 6px 半透明滑块（`rounded_rect_alpha`，ACCENT alpha=120）；删掉 dock 那条与焦点无关的固定强调线；`cursor::invalidate()` 先 `restore()` 再标不可见，拖动时一串光标残影消失；浏览器链接改成"按下记目标、松手位移 <12px 才跳"，压着链接也能拖滚动；地址栏左侧加「首页」按钮，点一下回内置起始页。`make test` 50 PASS、`make test-gfx` 3 PASS

- **FS-1 完成 从盘加载用户程序闭环**：`tools/mkafs.py` 在主机上按 `kernel/src/disk.rs` / `afs.rs` 的布局写镜像（磁盘头 ADSK + 分区表 64 B 项 + 4 KiB 块 AFS1 超级块 + inode 位图/块位图/inode 表/根目录项），`build/user/*.bin` 一次打进去；`make img` 自动调用。内核侧 `load <名字>` 读文件 → `task::run_from()` 装新地址空间 → 切 EL0 → 任务 exit 自动回 shell；`task::pick()` 让原有 `run/runp/runf/iso/fp/wx/yield` 也优先吃盘，盘不在才用内嵌副本（树莓派无盘路径不断）。新增 `make test-fs`：virtio-blk 上线、根目录有 hello、`load` 真读盘、EL0 跑起来、跑完回 shell、错名字有提示、`run` 也走磁盘 —— 7 项全 PASS

- **FS-2 完成 随机读与目录遍历（AF-5 / AF-6 收口）**：`afs::read_at()` 按字节偏移逐块从块缓存取，不再整文件复制；`afs::dir_ent()/dir_count()` 让 `readdir` 能翻目录。VFS 层加目录句柄（`dir/dino/dpos`）、`lseek`（SEEK_SET/CUR/END，允许指到尾部之后）、`meta_of()`；`openat("/")` 与非只读目录自动走 `opendir`。syscall 补 61 readdir（32 字节项：ino/typ/namelen/name[24]）、62 lseek、80 fstat。`cat` 改流式（一次一块，19 KiB 的 README 能从头打到尾）。新增用户程序 `user/fss.S`（lseek→fstat→read→readdir），`make test-fs` 加到 11 项断言：`lseek → 19455`、`fstat size=19455 ino=8 mode=644`、`readdir → 256 字节`、从 19 KiB 文件里真的读到了第一块之后的内容

- **P5-6g 完成 v1.0.4 桌面体验收尾**：桌面网络窗完成扫描/选热点/密码软键盘/连接状态闭环；QEMU `wifi demo` 仅为界面演示，真机 802.11 仍待 #28。310 个占位 `.ase` 改为 352–735 B 可变长包体，设置包页补齐大小列与短分类；aedit 支持鼠标按 UTF-8 显示宽度切行定位、批量事件排空与单次重绘。QEMU 交互截图与 `make test` 49 PASS 已留存于 `build/`；v1.0.4 已推送 main/tag 并发布 GitHub Release，9 个资产通过 sha256 校验。
- **BOARD-4 QEMU 数据读闭环（#28 阶段进展）**：修正 SDHCI 响应类型编码、16 位命令/中断寄存器访问、命令完成后误清 BRR、BRR/BWR 位颠倒、读传输方向位、中断使能、数据端口多读字与 TC 清除；新增 OCR 容量类型判断，SDSC 用字节地址、SDHC 用块地址，并按 SDHCI R2 寄存器映射还原 CSD。MBR 探测只保留 AsterFS 数据分区，`cache/afs` 统一通过 `disk::afs_start()` 定位 p2。QEMU `raspi3b` 实测 `sectors=2097152`、`df` 显示 2047 块/87+ inode、`cache` 8 槽、`disk` 显示 `MBR + AsterFS`；默认 QEMU virt `make test` 49 PASS / 0 FAIL。真实树莓派 SDHCI/SDIO 与 WiFi 链路仍未验证。
- **v1.0.5 已发布**：补全 Ubuntu 构建/打包依赖与 `tools/setup-env.sh`；QEMU 交互目标默认启用可解析的 TCG 多线程参数，新增 `tools/run.sh` 与 `tools/termux-run.sh`；`tools/mksdk.sh` 生成完整 SDK（aster-pkg、AsterLibc、星语编译器/sysroot/XUI、文档与示例）和独立 `aster-xing-1.0.5.tar.gz`；Termux zip 附带 `xing/`、预编译 `.asp`、`TERMUX.md` 与星语工作台启动说明；`xhello.asp` 纳入默认 AsterFS 镜像。全量 `mkdist.sh` 退出码 0，`make test` 49 PASS / 0 FAIL，Release 上传 10 个文件（8 个发行资产 + 2 份 SHA-256 清单），xmwx 与 xmwx-star 双官网已同步。
- **v1.0.6 已发布**：新增 `tools/xing_lexicon.py` 数据驱动词法目录（766 个唯一符号，覆盖核心语法、类型、运算符、内建、标准库、XUI 布局、平台与编辑器）；新增 `tools/xingrun.py` 跨平台解释器、`tools/xing.py` 统一入口、`tools/xing_editor.py` Tkinter 编写器和 `tools/test-xing.py` 离线回归；`xui.py` 扩展 `hbox/vbox/grid`、`tabs/table/slider/progress/checkbox/switch/input` 等布局词法并生成可交叉编译 C；`mksdk.sh` 与 `mkrelease.sh` 产出 Linux、Windows、Termux、全平台 ZIP/TAR.GZ 资产，新增 `docs/PLATFORM.md` 与 `docs/XING-LEXICON.md`。全量 `mkdist.sh` 退出码 0，`make test` 49 PASS / 0 FAIL，`test-xing` 与 SHA-256/压缩包完整性通过；GitHub Release `v1.0.6` 上传 17 个文件，xmwx 与 xmwx-star 双官网已同步。真机树莓派 SDHCI/SDIO、BCM43438 与 WPA2 仍保持未上机验证边界。
- **LOW-1 完成 拆掉底层的写死限制（v1.0.10）**：① `mmu::load_elf` 去掉 `img.n > 2` 的硬拒绝，最多 8 个 `PT_LOAD`，每段都必须落在代码 VMA（16 KiB）或数据 VMA（`0x44405000..0x44425000`）里；新增 `mapped_phys()`，`.text/.rodata/.data` 挤在同一页时复用已映射物理页，不再重复 `frame::alloc`（旧写法会覆盖页表项、泄漏页帧）；代码段允许从 VMA 中间开始，`code_end` 取各代码段最大值当入口校验上界。② `load` / `elf` 的读缓冲从 `[u8; 4096]` / `[u8; 16384]` 静态数组改成 `frame::alloc_pages(VFS_CAP/4096)` 的连续页（40 KiB），`disk_buf_get/disk_buf_put` 借还成对，读失败也归还。③ `boot/main.c` 内核分段循环从 `i < 32`（32 × 40 KiB = 1.25 MiB 上限，内核一长就被截断、校验报"分段缺失"）改成 `KSEG_MAX_N = 128`；本版内核 1,406,224 字节 = 35 段，旧引导器会少读 3 段。④ 新增 `user/seg3.S` + `user/seg3.ld`：`.text` 0x44400000 / `.data` 0x44405000 / `.far` 0x44408000（中间空一页强制切段），文件 29,736 字节，程序核对第三段首 8 字节 `SEG3-MAG`、第 2 页 `0x44454633`、数据段首字节 `S`，全对打 `SEG3-OK`。QEMU 实测 `elf seg3` → `PT_LOAD 3 段 文件 29736 字节` → `SEG3-OK` 退出码 0；`make test` 54 PASS / 0 FAIL，`make test-elf` 8 项全过
- **PKG-9 完成 真包与占位包分开（v1.0.9）**：`tools/mkpkg.py` 加 `REAL_BINS` 表，`echo / cat / ls / libcdemo / elfdemo` 五个包的包体直接写构建产物 ELF（文件缺失就自动退回占位体，绝不假装）；`pkgidx::PkgEnt` 新增 `exec: bool`，`pkg info` 对真包打“包体 : 96 字节头 + N 字节 ELF（\x7fELF 魔数）/ 运行 : pkg run 名”，对占位包打“无二进制”；新增 `pkg run <名>`：剥掉 96 字节头后把 ELF 交 `task::run_elf_named()`，走 `mmu::load_elf` 装进新地址空间切 EL0，跑完打印退出码；占位包则直说“只有头和说明文字”并给出 `pkg list apps` / `pkg get <url>` 的正路。分类加到 12 个（`apps` = Aster 自带应用），设置页 chips 一行 13 格（格宽 40→38 塞得下），概览多打一行“带可执行 ELF 的 5 个”。QEMU 实测 `pkg run libcdemo` 打出 `PRINTF-OK …` 退出码 0、`pkg run elfdemo` 走两段 PT_LOAD、`pkg run python3` 被如实拒绝；`make test` 54 项全绿（新增 315 包 / 12 类、真包标记、pkg run、占位拒绝四条断言）
- **HTML-TBL 完成 浏览器表格（v1.0.8）**：`html.rs` 不再"逐字折行"处理表格，而是 `<table>` 开始攒格子（40 行 × 6 列 × 36 字缓冲）、`</table>` 时按每列最宽内容定列宽（上限 18 半角位，超 76 位宽就循环削最宽列、保底 3），一次落成 kind 10（正文）/11（表头）的行；`web.rs` 给表头压细线、正文用略亮灰。列宽按"半角 1 / 汉字 2"计，正好对上位图字体的 8px/16px 网格，6 行分隔符落在同一像素列。命令侧 `web` 报"表格 : N 张 · M 行 × 最多 K 列"，新增 `web text` 把解析结果按 `[kind] 内容` 打到串口（每行 10 ms 节拍，避开 16 字节 UART FIFO 丢字），无屏也能核对排版。内置起始页加了一张真规格表；`make test` 51 项全绿，新增两条结构断言（表格统计 / 6 行分隔符同列）。

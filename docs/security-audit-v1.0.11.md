# Aster OS 安全审计回应（v1.0.11）

对 GPT 那份《Aster OS 安全审计与 UI 现代化改造报告》逐条核对后的处理记录。
原则：能拿代码和实测证明的说"已修"，没动的就说"没动"，别把设计意图写成安全属性。

| 编号 | 报告结论 | 复核结果 | v1.0.11 状态 |
|---|---|---|---|
| SEC-001 | 设备解锁码可预测 | **成立**（公开 EX3 即可复现） | **已修**：改 RSA-2048 签名授权 |
| SEC-002 | 开发者激活码可用公开材料复现 | **成立**（同一类问题） | **已修**：同样改签名，并绑编号 |
| SEC-003 | 引导信任根可疑 | **部分成立**：对称密钥编进引导器，挡不住持有发行二进制的人；无降级保护 | **未修**，已登记（需引导器内置 RSA 公钥 + 版本计数器） |
| SEC-004 | 自研网络栈攻击面大 | **待测**：Rust 边界检查在，但 virtio 环形队列是 `unsafe` 裸指针 | **未修**，已登记（恶意包测试集 + 模糊测试） |
| SEC-005 | 每任务 fd 表未完成 | **成立**：16 个槽是全局数组，任何任务能关别人的句柄 | **已修**：fd 加归属，系统调用按调用者校验 |
| 工程管理 | README 与 roadmap 状态不同步 | 成立（局部） | 本次同步了 DL/测试模式相关段落 |
| 报告 B | Aster Aurora UI 改造 | 属设计提案，不是缺陷 | 未动，见文末 |

## SEC-001 设备解锁码：已修

**问题**：`code = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3[16]), "UNLOCK")[:8]`，
EX3 在 `dl` / `dl info` / 串口日志 / `build/manifest.txt` 里都是公开的，谁拿到 EX3 谁就能算出码。
实测旧工具对着公开 EX3 直接出码（`E24204DE64C8293C`），设备锁等于没有钥匙。

**修法**：设备内只放 RSA-2048 公钥（`kernel/src/dlkey.rs`），私钥 `keys/dl-unlock.pem` 只在开发机、
被 `.gitignore` 挡住。解锁要签名文件 `dl-unlock.sig`：

```
M = "ASTER-DL-UNLOCK-V2|" ‖ EX3 公开段(32 hex)
S = RSA-2048 PKCS#1 v1.5 / SHA-256，256 字节
内核：rsa_verify_sha256(N, S, SHA256(M))     ← 复用 bigint.rs（TLS 证书链那套，无新算法）
```

签名消息绑 EX3 ⇒ 一张签名只认这一台；`dl unlock <512 hex>` 或读根目录 `dl-unlock.sig` 两条路。
`dl` / `dl info` 不再打印任何能算出授权的东西，只打公钥指纹（`EB935C2DC9CE889E`）供核对。

**换过一次钥匙（记录）**：v1.0.11 首次打包时 `tools/mkrelease.sh` 的源码包没排除 `keys/`，
私钥进了 `aster-os-1.0.11-src.tar.gz` 并上传了约十分钟。发现后立刻下架该资产、
用 `keygen` 轮换密钥（指纹 `3E44BBB81D0F0593` → `EB935C2DC9CE889E`）、重编内核与全部发行物；
`mkrelease.sh` 现在显式 `--exclude=keys --exclude='*.pem' --exclude='*.key'`。
这就是"私钥是唯一秘密"的代价：任何一次打包疏忽都等于把锁送人。

**验证**（QEMU + virtio-blk 真盘）：

- 无签名：`解锁失败：没有这个文件`，`dl` 仍锁定，`ex` 被拒。
- 有效签名：`DL 锁已解开 … 公钥指纹 EB935C2DC9CE889E`，`ex` 正常进 `#`。
- 篡改签名（翻 1 bit）：`解锁失败：签名无效，或者不是给这台机器签的`。
- 旧 16 位派生码：`V1 派生码已废除（SEC-001）`。
- `dl selftest`：编译期固定签名验一遍，`make test` 里有断言，CI 不依赖私钥也能证明验签链路没坏。

## SEC-002 开发者激活码：已修

**问题**：`k1/k2/k3 = SHA256(标签 ‖ EX3)`，第三把再拼可见编号。三个输入全公开，
三层 HMAC 只是把公开值洗了三遍，没有秘密。

**修法**：`M = "ASTER-DL-TEST-V2|" ‖ EX3 ‖ "|" ‖ 编号十进制`，同样 RSA 验签。
设备 `dev` 出编号 → 开发机 `tools/aster-unlock.py test --id <编号>` → `dev activate`。
换号（`dev new`）旧签名立即失效，这就是报告要求的"防重放"。
实测：编号 261305 签名激活成功；拿别的编号的签名激活失败。

## SEC-005 每任务 fd 表：已修（部分）

**问题**：`kernel/src/vfs.rs` 里 `static mut FDS: [Fd; 16]` 是全局的，`Fd` 没有归属字段。
任何任务只要猜到 fd 号，就能 `read` / `write` / `close` 别的任务打开的文件。

**修法**：`Fd` 加 `owner`；SVC 入口把 `sched::current_id()` 交给 `vfs::set_caller()`；
`read/write/close/lseek/readdir/meta_of` 一律过 `allowed()`（`owner == 0` 的内核句柄放行，
其余只认原主）。内核内部路径（`formats.rs`、`shell.rs`）继续用 `owner = 0`，行为不变。

**残余**：槽位仍是 16 个全局名额，一个任务能把名额占满（拒绝服务，不是越权）；
真正"每任务独立命名空间"要等 fd 表挂到 `Space` 上，登记到路线图。

## SEC-003 引导信任根：没修，说明白

`boot/manifest.h` 里的 `ASTER_BOOT_KEY` 是**对称密钥**，随构建生成、编进引导器二进制。
`avp_check_with()` 用它算 L2 MAC 和 L3 链，能挡住"镜像被改坏 / 清单和镜像不配对"，
但挡不住"拿到发行版 boot.bin 的人"——他手里就有那把钥匙，可以自己伪造 manifest + MAC。
另外清单里没有版本号，A/B 槽回滚可以退到旧镜像（`update rollback` 是显式功能，但没有防降级计数器）。

真修需要：引导器里放 RSA 公钥（C 侧实现 2048 位模幂，或用 P-256 验签）、清单加单调版本号、
OTA 只接受版本 >= 当前。这条登记为 v1.0.12 的首项，不在本版硬塞。

## SEC-004 网络栈：没修，说明白

`kernel/src/net.rs` 是个 1466 行的自研栈（ARP/IPv4/ICMP/UDP/TCP/HTTP + virtio-net）。
Rust 侧切片有边界检查，越界只会 panic 成可见崩溃；真正危险的是 virtio 环形队列那 51 处
`unsafe` 裸指针（描述符链、avail/used 环）。要下结论必须上恶意包测试集和模糊测试，
这版只登记，不假装审过。

## 工程管理

`README.md` 与 `docs/roadmap.md` 里关于 DL 锁 / 测试激活的描述已同步到签名授权；
新增本文件作为"审计结论的唯一出处"，避免以后再出现两份互相打架的状态说明。

## 报告 B（UI）

报告 B 是设计提案（Aster Aurora 色板、Dock、吸附、控制中心、玻璃分级…），不是代码缺陷。
其中 P0 项（深空背景 `#0B1020`、顶栏 32–36px、居中 Dock 64–76px、圆角 14px、Inter/Noto/JetBrains Mono、
140–260ms 动效曲线）可以直接落到 `theme.rs` / `frame.rs`；但它们要改的是整屏视觉，
不适合和安全修复混在一次发版里——那会让"这版到底改了什么"没法核对。
UI 部分留作独立阶段（见 roadmap `UI-1`）。

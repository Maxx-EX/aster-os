# DL 锁、Extreme 与测试激活

这三样是三层，别混：

| 层 | 名字 | 是什么 | 谁能开 |
|---|---|---|---|
| 1 | **DL 锁**（Device Lock） | 设备锁，默认上锁。锁定期间底层命令（`peek/poke/fmt/mkfs/刷写`）全部拒绝，Extreme 也开不了 | 设备上有开发者私钥签的 `dl-unlock.sig`，`dl unlock` 验签通过 |
| 2 | **Extreme** | 等同安卓的 root：提示符 `$`→`#`，可读写内核内存、格式化磁盘、刷固件 | DL 解锁后 `ex`；`ex off` 或 `dl lock` 收回 |
| 3 | **测试模式** | 开发者内定编号激活的调试态 | 设备 `dev` 显示随机 6 位编号，开发者签这个号，设备 `dev activate` |

## 0. v1.0.11 为什么改掉旧派生码（SEC-001 / SEC-002）

v1.0.10 及以前：

```
解锁码 code = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3[16]), "UNLOCK")[:8]
激活码 c3   = 三层 HMAC(k1/k2/k3)，k1..k3 全由公开标签 + EX3[16] + 可见编号派生
```

**两个都能被人算出来**：EX3 是 `dl` / `dl info` / 串口日志 / `build/manifest.txt` 里公开的值，
标签是写在 `kernel/src/dl.rs` 里的常量，编号是设备上屏的 6 位数。所以"拿到 EX3 就能算出解锁码"
（实测：旧 `python3 tools/aster-dev.py unlock` 对着公开 EX3 直接出码 `E24204DE64C8293C`），
设备锁形同虚设；测试模式同样的毛病——三层 HMAC 只是把公开输入洗了三遍，没有引入任何秘密。

v1.0.11 起改成**非对称签名**：设备里只有公钥，私钥只在开发者机器上（`keys/dl-unlock.pem`，
`.gitignore` 挡住，不进仓库也不进发行包）。攻击者拿得到 EX3 也没用——他缺的是私钥。

```
消息  M_unlock = "ASTER-DL-UNLOCK-V2|" ‖ EX3 公开段(32 hex)
签名  S = RSA-2048 + PKCS#1 v1.5 + SHA-256(M_unlock)   （256 字节）
设备  rsa_verify_sha256(N, S, SHA256(M_unlock))        ← 复用 kernel/src/bigint.rs（TLS 那套）
```

## 1. 解锁流程

```
# 开发机（一次性，私钥就位后不用再跑）
python3 tools/aster-unlock.py keygen          # → keys/dl-unlock.pem（600，别提交）
python3 tools/aster-unlock.py pubkey          # → 内核要用的 N 数组，贴进 kernel/src/dlkey.rs

# 每次要解锁
python3 tools/aster-unlock.py unlock          # → dl-unlock.sig（EX3 读 build/manifest.txt）
```

把 `dl-unlock.sig` 放进镜像根目录（`mkafs.py ... dl-unlock.sig=dl-unlock.sig`，或走 `update fetch`
落到 `/dl-unlock.sig`），然后：

```
dl info               # 看本机 EX3、公钥指纹 EB935C2DC9CE889E
dl selftest           # 验签链路自检（固定签名，不需要私钥）
dl unlock             # 读根目录 dl-unlock.sig 验签
dl unlock <512 hex>   # 也可以直接粘签名（命令行缓冲已放到 640 字节）
dl lock               # 重新上锁
```

指纹对不上说明内核里嵌的不是你手里这把公钥：重新 `pubkey` → 换 `dlkey.rs` → `make image` 重刷。

## 2. 绑定与防重放

- 消息里带 **EX3 公开段**，所以一张签名只在这台机器上有效，搬到别的设备直接失效。
- 签名文件裸 256 字节、或 512 个 hex 文本都收（空白随便加），方便复制粘贴。
- 锁状态只存在内存，重启一律回到锁定。
- 没有有效期字段：签名就是"这台机器的底层模式授权书"，长期有效；要吊销就换钥匙并重刷内核
  （换钥匙 = 换 `dlkey.rs` 里的 N，旧签名全废）。

## 3. 测试模式

```
设备：  dev                                              # 显示随机 6 位编号，比如 261305
开发机：python3 tools/aster-unlock.py test --id 261305    # → dl-test.sig
设备：  dev activate                                     # 读根目录 dl-test.sig；或 dev activate <512 hex>
```

消息是 `"ASTER-DL-TEST-V2|" ‖ EX3 ‖ "|" ‖ 编号十进制`：签名绑了编号，`dev new` 换号后旧签名立刻失效。

## 4. 刷机软件

`tools/aster-dev.py` 保留旧命令名，内部转调签名工具（老脚本不用改）：

```
python3 tools/aster-dev.py unlock              # → dl-unlock.sig
python3 tools/aster-dev.py devcode --id 123456 # → dl-test.sig
```

真正实现：`tools/aster-unlock.py`（`keygen / pubkey / unlock / test / verify`）。

## 5. 边界（诚实写）

- **私钥在开发机上**：这是整个方案唯一的秘密。备份丢了就得重签公钥、重刷内核；被偷了就等于设备锁被绕过。
  建议离线保管或放带口令的 keystore。
- **打不到物理攻击者**：能改引导器二进制的人可以直接跳过 DL 锁（见 `docs/security-audit-v1.0.11.md` SEC-003）。
  签名挡的是"拿到串口 / EX3 就想动手"的人，不是拿烙铁的人。
- 测试模式激活后不改变 DL / Extreme 状态，三者互相独立。
- 锁状态不落盘；"永久解锁"仍要等阶段九的安全分区。

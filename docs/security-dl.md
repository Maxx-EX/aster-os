# DL 锁、Extreme 与测试激活

这三样是三层，别混：

| 层 | 名字 | 是什么 | 谁能开 |
|---|---|---|---|
| 1 | **DL 锁**（Device Lock） | 设备锁，默认上锁。锁定期间底层命令（`peek/poke/fmt/mkfs/刷写`）全部拒绝，Extreme 也开不了 | 用 **ASTER 刷机软件**按本机 EX3 算出 16 位码，`dl unlock <码>` |
| 2 | **Extreme** | 等同安卓的 root：提示符 `$`→`#`，可读写内核内存、格式化磁盘、刷固件 | DL 解锁后 `ex`；`ex off` 或 `dl lock` 收回 |
| 3 | **测试模式** | 开发者内定编号激活的调试态 | 设备 `dev` 显示随机 6 位编号，开发者用 `tools/aster-dev.py` 换激活码，设备 `dev <码>` |

## 1. DL 解锁码怎么来

设备里不让任何人手算，必须过刷机软件：

```
K      = SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3[16])
code   = HMAC-SHA256(K, "UNLOCK")[:8] → 16 个大写 hex
```

EX3 是本次构建的 128 位指纹（`build/manifest.txt` 的 `ex3=` 行，也是顶栏那串的前 16 字节）。设备上 `dl` / `dl info` 会打印本机 EX3 公开段，刷机软件读它算码；码对了 `dl unlock` 才解。

重启一律回到锁定——锁状态不落盘，断电即锁。

## 2. 测试激活为什么是三层

设备只显示 6 位编号，激活码是三把不同钥匙的 HMAC 链，输进来的**不是编号本身**：

```
k1 = SHA256("ASTER-DL-TEST-K1" ‖ EX3[16])
k2 = SHA256("ASTER-DL-TEST-K2" ‖ EX3[16])
k3 = SHA256("ASTER-DL-TEST-K3" ‖ EX3[16] ‖ id_le32)     ← 第三把绑编号
c1 = HMAC(k1, id_le32)
c2 = HMAC(k2, c1)
c3 = HMAC(k3, c2)
code = c3[:8] → 16 hex
```

三把钥匙彼此独立派生，第三把还绑了编号：换编号 → 旧码立即失效（`dev new`）。设备侧逐字节比较、不提前返回。

## 3. 刷机软件

`tools/aster-dev.py`（挂在 `afp-flash.py` 同一条刷机流程里）：

```
python3 tools/aster-dev.py unlock                     # 打印解锁码（EX3 读 build/manifest.txt）
python3 tools/aster-dev.py devcode --id 123456        # 打印某编号的激活码
python3 tools/aster-dev.py both --id 123456 --ex3 <64hex>
```

设备侧对应：

```
dl              # 看锁状态、本机 EX3
dl info         # 打印本机解锁码（现场对码用）
dl unlock <码>   # 解锁
dl lock         # 重新上锁（Extreme 一并关）
ex / ex off     # Extreme
dev             # 看编号 / 激活 / dev new / dev off / dev state
```

## 4. 边界（诚实写）

- 解锁码派生的 EX3 会打印在串口与 `dl info` 里，拿到串口的人能自己算——它挡的是"随手乱动固件"，不是物理攻击者。
- 测试模式激活后不改变 DL / Extreme 状态，三者互相独立。
- 锁状态只存在内存里，重启即锁；要"永久解锁"得等阶段九的安装器把解锁标记写进安全分区。

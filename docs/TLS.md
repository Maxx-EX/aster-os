# TLS 在 Aster 上怎么落

目标很朴素：`web https://…` 能打开、能看清对方的证书到底是谁签的、证书过期就拒绝。
不用现成库——这条栈要能被审，也顺便把密码学在这台机器上真正跑起来。

## 已经落地的（P6-3a）

| 件 | 位置 | 内容 |
|---|---|---|
| 大整数 | `kernel/src/bigint.rs` | 64 个 u32 limb = 2048 bit；`from_be`/`to_be`/`cmp`/`sub`/`mul`（64×64→128 limb）/`rem`/`modmul`/`modpow_65537` |
| RSA 验签 | 同上 `rsa_verify_sha256` | PKCS#1 v1.5：`00 01 FF…FF 00 || DigestInfo || SHA-256`，DigestInfo 前缀 19 字节逐字节比对 |
| AES-128-CBC | `kernel/c/aes128.c` | S-box/逆 S-box 表驱动，CBC 链式 + PKCS#7 去填充；返回去填充后的长度，失败 -1 |
| 自检 | `kernel/src/tls.rs` + `tls` 命令 | 两组离线向量，全过才打印"基础件就绪" |

### 为什么 RSA 只做公钥

TLS 客户端只验签、只用公钥指数 `e = 65537`。65537 = 2^16 + 1，所以一次模幂 = 16 次模平方 + 1 次模乘，**不需要私钥、不需要 Montgomery、不需要常数时间**——攻击者能测的全是公开数据。因此 `rem` 用最直白的按位长除，代价可接受（QEMU TCG 下整条 RSA 自检 98 ms）。

### 一个真实的坑：余数寄存器必须比模数宽一位

`rem` 最初用 64 limb 的余数做移位。2048 位模数最高位是 1，余数最大能到 `m-1`，左移一格就够 `2^2048`，窄寄存器会把这一位直接丢掉——商立刻算错，验签随机失败。
现在余数用满 128 limb 宽移位（`cmp_wide` / `sub_wide`），再用 Python 大整数逐位对拍确认。

### 另一个坑：AES 的轮密钥与状态下标

手写 AES 时最容易被两件事绊住：
1. 轮密钥扩展里 `w[i] = w[i-4] ^ w[i-1]`，下标是"上一个字节"，不是"上一个字的同位字节"；
2. 状态按列存 `s[4*c+r]`，`InvShiftRows` 是行右移（`s[4*c+r] = t[4*((c+4-r)%4)+r]`）。

这两处任意一处错，明文都只对第一个字节——看起来"差不多对"，其实全错。所以这套代码放在 C 侧，宿主 `gcc` 直接对 NIST SP800-38A 向量验证（`6bc1bee2…`），确认了再进内核。

## 证书：从 DER 到"这站能不能信"（P6-3b-1）

| 件 | 位置 | 内容 |
|---|---|---|
| DER | `kernel/src/der.rs` | TLV 读取（短/长长度）、SEQUENCE 迭代、INTEGER 去前导 0、BIT STRING 去未用位、OID 比较、UTCTime/GeneralizedTime → Unix 秒（自己实现 days_from_civil） |
| X.509 | `kernel/src/x509.rs` | tbsCertificate 原始字节、issuer/subject、SPKI→RSA(n,e)、有效期、SAN dNSName、basicConstraints CA |
| 验签 | 同上 `verify_by` | 用签发者公钥对 tbs 的 SHA-256 做 PKCS#1 v1.5 验签 |
| 命令 | `tls cert` | 解析内嵌测试链，输出 CN / 有效期 / SAN / 链式结论 |

`tls cert` 的实测输出（QEMU 里跑出来的）：

```
leaf 解析            通过（935 B）
issuer CN            Aster Test Root CA
subject CN           aster.local
有效期               2026-11-30 → 2035-02-16（覆盖当前时间：是）
SAN                  aster.local / www.aster.local（匹配 aster.local：是）
链式验签             CA→leaf 通过 · leaf 自签 拒绝（应为拒绝）
CA 标记              basicConstraints CA=TRUE
结论                 证书链可信
```

### 坑：signatureAlgorithm 是 SEQUENCE，不是 OID

`Certificate` 里 `signatureAlgorithm` 是 `SEQUENCE { OID, NULL }`，直接拿外层 tag 去比 OID 会永远不等——表现是"EM 解出来完全正确（`00 01 FF…FF` + DigestInfo + 哈希都在），但验签结论是失败"。改成先取 `SEQUENCE` 的第一个子元素再比 OID 就通了。这个错误靠打印 `em` 的头部与尾部哈希才定位到：数学没错，错在读结构。

### 负向断言

"leaf 用 leaf 自己的钥匙验自己" 必须失败——它不是自签证书。自检把这条也当断言，防止哪天把验签写成了恒真。

## 自检向量怎么重生成

```bash
# RSA：签一条消息
openssl genrsa -out /tmp/k.pem 2048
printf 'hello aster' > /tmp/msg.bin
openssl dgst -sha256 -sign /tmp/k.pem -out /tmp/sig.bin /tmp/msg.bin
openssl rsa -in /tmp/k.pem -noout -modulus

# AES：带 PKCS#7 填充的一段记录体
python3 - <<'PY'
from Crypto.Cipher import AES
key=bytes.fromhex("2b7e151628aed2a6abf7158809cf4f3c"); iv=bytes(range(16))
pt=b"hello aster tls"+b"\x01"
print(AES.new(key,AES.MODE_CBC,iv).encrypt(pt).hex())
PY
```

把模数、签名、哈希、密文填进 `kernel/src/tls_vec.rs`（字段名有注释），`make boot && make sign && make img` 后 `tls` 复验。

## 下一阶段（P6-3b）

1. **DER 解析**：从 `Certificate` 里取出 `subjectPublicKeyInfo` 的 RSA 模数与指数，并拿到 `notBefore`/`notAfter`、`subjectAltName`。
2. **证书链**：至少支持一条根 + 一张站点证书；自签测试用宿主 `openssl s_server`，公网用固定 SPKI pin（先钉一个根，别指望一次做完整信任库）。
3. **握手**：`ClientHello`（只报 `TLS_RSA_WITH_AES_128_CBC_SHA256`）→ `ServerHello`/`Certificate`/`ServerHelloDone` → `ClientKeyExchange`（48 字节 pre-master，RSA 加密）→ `Finished`。
4. **记录层**：HMAC-SHA256（内核 C 侧已有 `aster_c_hmac`）+ AES-CBC，显式 IV，记录分片与重组。
5. **PRF**：TLS 1.2 的 P_SHA256。

风险要说在前面：现代公网服务器大多已禁用静态 RSA 密钥交换，只留 ECDHE。所以这一阶段的目标是**先把本地 `openssl s_server` 打通、把证书校验与拒绝逻辑做对**；公网 https 还需要 ECDHE（P-256），那是再下一刀。

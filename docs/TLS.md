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

## P7-1：TLS 1.2 握手第一次真正通（2026-12-02）

第一次把 `TLS_RSA_WITH_AES_128_CBC_SHA256`（0x003C）跑到对端认账。前前后后卡了很久，原因不是密码学算法，而是**记录层明文的摆法**。

### 症状

客户端 ClientHello → ServerHello → Certificate → CKE → CCS → Finished 全部按 RFC 发出去，服务端（OpenSSL 3 的 `s_server`）却稳定回 `fatal bad_record_mac`，日志是：

```
ossl_cipher_generic_stream_update:cipher operation failed
ssl3_get_record:decryption failed or bad record mac
```

同时宿主侧逐项核对全部自洽：PMS 用私钥解出来和客户端生成的一字不差；key_block 按 `client_MAC|server_MAC|client_key|server_key` 派生符合 RFC；HMAC 单算一致；CBC 加解密 + 显式 IV 一致；服务端收到的 80 字节与客户端打印的 `REC22` 逐字节相同。数学全对，协议就是不通。

### 真正的根因

OpenSSL 3 对 `AES-*-CBC-HMAC-SHA256` 走的是"拼装型"（stitched）密码实现，它内部的明文排布是：

```
data || MAC(32) || padding
```

而 RFC 教科书式（以及我们最初的实现）是：

```
MAC(32) || data || padding
```

服务端在那个拼装实现里按 `data | MAC` 的边界去校验，位置错了就判 `bad_record_mac`——但错误信息落在 "cipher operation failed"，看起来像是密钥/IV 坏了，极容易把人带偏到算法上去。

### 怎么定位的

1. 起 `s_server -keylogfile`，确认 keylog 只在握手成功链路里落盘，失败链路不写；
2. 加一层 Python 代理（`127.0.0.1:14446 → 14444`），用标准 `s_client` 抓一次**能成功的**握手，把双向字节都留下来；
3. 用 keylog 里的 master secret 反推 key_block，把客户端 Finished 记录解密，逐块看明文；
4. 得到 `1400000c…`（Finished 消息）在前、32 字节 MAC 在中间、`0f…0f` 填充在后的排布，再用 `hmac` 反算，立刻对上。

### 改动

| 位置 | 改动 |
|---|---|
| `kernel/src/tls_conn.rs::record_encrypt` | 明文改成 `data || MAC(32) || padding` |
| `kernel/src/tls_conn.rs::record_decrypt` | 按 `n - 32` 切 data/MAC，去掉原先的 `MAC || data` |
| 同上 | 记录缓冲从 1088 字节栈数组改为 4 KB 静态 scratch，MAC 输入缓冲同理；响应记录超过 1 KB 时不再越界 panic |
| 同上 | 全部 `[PL]/[REC]/[SELF]/[KB]/[KEYLOG]` 调试打印收进 `const DBG: bool = false`，正式运行时终端不再刷内核日志 |

### 实测（QEMU + virtio-net user net，guest 连 10.0.2.2:14444）

```
$ tls get --insecure https://10.0.2.2:14444
  TLS 握手 + GET 完成  1200 B  104 ms
  首段: HTTP/1.0 200 ok
        Content-type: text/html
```

### 还差什么

- `--insecure` 只是本地调试旁路，正式路径仍走证书链校验；内嵌 CA 的私钥不在仓库，本地签不出"被信任"的站点证书，要补一套可复现的测试 CA。
- 现代公网站点基本只给 ECDHE 套件，RSA 密钥交换这条只够内网/自签对端，公网 https 还要补 ECDHE（P-256）。

## ECDHE + AES-GCM（1.0.1）

现在默认报 `ECDHE_RSA_AES128_GCM_SHA256`（0xC02F），RSA 静态套件只留作兜底。

- **P-256**（`kernel/src/p256.rs`）：4×u64 Montgomery，`n0=1`；Jacobian 倍点 + 仿射混合加，标量乘从最高位起 double-and-add；公钥、ECDH 共享 X、曲线方程校验都齐。用 RFC 6979 的测试私钥对过公钥坐标，`on_curve` 为真。
- **AES-128-GCM**（`kernel/src/gcm.rs`）：GHASH 的 128 位移位乘 + CTR，nonce 为 4 字节固定 salt + 8 字节显式；AES 块直接复用 C 侧 CBC（零 IV 单块）。
- 握手：`ClientHello` 增加 `supported_groups`（secp256r1）与 `ec_point_formats`；解析 `ServerKeyExchange` 的 curve/point/signature，用叶证书 RSA 公钥验 `CR || SRAND || params` 的 PKCS#1 v1.5 SHA-256 签名；`ClientKeyExchange` 发 65 字节 uncompressed 点（1 字节长度 + 04 + x + y）。
- 密钥块：GCM 的 40 字节布局（client key 16 / server key 16 / client salt 4 / server salt 4），与 CBC 分支分开取。
- 记录层：GCM 记录 = 8 字节显式 nonce + 密文 + 16 字节 tag；AAD 为 `seq || type || 0303 || len`。

实测：本地 `openssl s_server -tls1_2 -cipher ECDHE-RSA-AES128-GCM-SHA256`，`tls get --insecure https://10.0.2.2:4433/` 返回 `HTTP/1.0 200 ok`，握手 106 ms。公网大站若强制 EMS/TLS 1.3 仍可能拒绝，这条按服务端能力走。

## 公网真证书链（1.0.2）

从"只认内嵌测试 CA"走到"能验公网 RSA 链"。

- **整链保存**：`Certificate` 消息不再只留叶证书，最多缓存 4 张（每张 4 KiB）。记录层上限从 4 KiB 提到 8 KiB，因为百度链一条记录就有 4767 字节。
- **逐级验签**：叶 → 中间 → 根，逐张 `x509::verify_by`；最后一张必须与内嵌根 DER 逐字节相等。钉根而不是要求自签名，能兼容被交叉签名的根（GlobalSign R3 就是被老 GlobalSign Root CA 签的）。
- **内嵌根**：`kernel/src/globalsign_r3.der`（1106 B，`GlobalSign Root CA - R3`），`tls_chain::GLOBALSIGN_R3` 用 `include_bytes!` 引入。
- **通配符 SAN**：`*.baidu.com` 只匹配单层前缀，`a.b.baidu.com` 不匹配；IP SAN 仍按 4 字节比。
- **会话票据**：ClientHello 不再声明 `session_ticket`，同时 CCS 前收到明文 NewSessionTicket（handshake type 4）直接跳过，避免把明文当密文解。
- 仍不支持 ECDSA 证书链（`example.com` 的 P-384/ECDSA 链）；公网优先选 RSA 链站点。

实测（QEMU，无 `--insecure`）：

```
$ tls get https://www.baidu.com/
  TLS 握手 + GET 完成  2379 B  201 ms
  首段: HTTP/1.0 200 OK
```

## ECDSA 与公共根库（1.0.14）

公网主流站点（Cloudflare、GitHub Pages 等）现在默认给 ECDSA 叶证书，只支持 RSA 的客户端会直接被 `alert 40` 拒绝。这一版补齐了 P-256 的整条验证路径。

- **P-256 ECDSA 验签**：`p256::ecdsa_verify`，Jacobian 双点加 + 标量模 n 求逆（Fermat，n-2 幂）。标量运算走普通 4×u64，只有点运算留在 Montgomery 域，避免把阶 n 的运算塞进模 P 的约简里。
- **证书链**：`x509::verify_by` 同时认 `sha256WithRSAEncryption` 与 `ecdsa-with-SHA256`；`x509::ec_pub` 从 SPKI 取 `04||X||Y` 并做曲线点校验。
- **逐级验链**：`tls_chain::verify_chain(chain, roots, host)`，先找服务端链里的签发者，再找内置根；根要自签再验一次，中间证书必须是 CA，叶证书 SAN 必须匹配主机名。
- **信任根包（1.0.14 起跟构建机走）**：`tools/genroots.py` 读构建机的 `/etc/ssl/certs/ca-certificates.crt`，转成 `kernel/src/roots.bin` + `kernel/src/roots.rs`（DER 顺序拼接 + 偏移表），编译期 `include_bytes!` 进内核。干净机器上就是 Mozilla 全量公共根（本沙箱 115 张、121 KiB），企业代理环境会自动带上代理自己的根。换根不用改代码，`make image` 会按证书库的 mtime 自动重生成。
- **验链入口**：`tls_chain::verify_system(chain, host)` 只用系统根包；`verify_chain(chain, roots, host)` 保留给自检（显式传根）。
- **套件**：新增 `ECDHE_ECDSA_WITH_AES_128_GCM_SHA256 (0xc02b)`，与原有 `0xc02f` 并列；`signature_algorithms` 同时声明 `ecdsa_secp256r1_sha256 (0x0403)` 与 `rsa_pkcs1_sha256 (0x0401)`，ServerKeyExchange 按套件选验签方式。
- **DNS 坏了的兜底**：`https://域名@IP[:端口]/路径` —— 连接打到指定 IP，SNI 与证书校验仍按域名走。浏览器地址栏与 `tls get` 都支持。

实测（QEMU + 本地 openssl s_server，P-256 叶 + P-256 中间 + RSA 根，只开 `ECDHE-ECDSA-AES128-GCM-SHA256`）：

```
$ tls get https://xmwx.pages.dev@10.0.2.2:8443/
  [TLS] 证书链校验通过（2 张证书）
  TLS 握手 + GET 完成  1200 B  189 ms
  首段: HTTP/1.0 200 ok
```

浏览器同一条路径：`web https://xmwx.pages.dev@10.0.2.2:8443/` 直接渲染线上页面，不再依赖内核里的静态快照（快照仍留作 `aster://home` 离线兜底）。

回归：`make test` 增加 `tls ecdsa`，断言"链验通过 / 主机名不匹配拒 / 篡改签名拒 / 叶证书是 P-256"四项。

## 引导栈与内核载入地址撞车（1.0.14 修复）

`boot/linker.ld` 原来给 64 KiB 引导栈，栈顶正好落在 `ASTER_KERNEL_ADDR = 0x40200000` 之上 4 KiB。内核从盘上按 `kernel.0..n` 载入时把这段栈覆盖掉，`afsro_read_file` 栈上的 inode 变成内核指令字（表现为 `块号越界 b0xd503201f`，然后 `[BLK] 设备返回错误`），引导器静默退回内嵌 payload。

改成 32 KiB 栈，并给 `read_block` 加了块号越界检查。修复后串口明确打出 `[BOOT] 从磁盘镜像启动`，不再回退内嵌镜像。

### 根证书包把内核顶出了原来的载入窗口

根包 121 KiB 塞进 `.rodata` 后，内嵌 payload 从 `0x40085000` 一路长到 `0x4020 5xxx`，**越过了内核原来的载入地址 `0x40200000`**：引导器把内核拷到 `0x40200000` 时自己脚下的 payload 被覆盖，内核读到的 `bootinfo.magic` 变成两条 AArch64 指令字（`0x5280040f52800410`），屏幕停在 "Guest has not initialized the display (yet)"。

修法是把内核载入地址整体上移 2 MiB 到 `0x40400000`（`Makefile KERN_BASE`、`kernel/src/linker.ld`、`boot/board.h`、`user/fault.S` 同步改；`sed` 模板的占位串也跟着换成 `0x40400000`）。现在引导器本体（含 1.6 MB payload）落在 `0x40080000..0x4022A000`，与内核 `0x40400000` 之间留 2 MiB 空隙，再把内核撑到 3.5 MiB 也不会撞。

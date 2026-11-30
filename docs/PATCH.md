# 打补丁（AUP1 更新包）

Aster 用 `.aup` 发补丁：28 字节头 + 任意主体，头里绑**本机 EX3 指纹**。
指纹不符的包一律拒绝，所以从 A 机器打出来的补丁刷不进 B 机器。

## 三步打完一个补丁

```sh
# 1. 拿本机 EX3（前 12 字节就是包头要的指纹）
#    QEMU 启动日志：[ASTER-SIGN] EX3 : EX3-5994491FACE50680-CF53DC009337BDCD
#    真机：cat /proc/ex3
EX3=5994491FACE50680CF53DC00

# 2. 打包（aster-pkg 里的 pkgtool，零依赖）
python3 ../aster-pkg/tools/pkgtool.py aup assets/patch/p1.aup \
    --payload build/apps/aedit.asp --ver 0x0101 --build 8 --ex3 $EX3

# 3. 进镜像（Makefile img 目标已带 p1.aup）或直接拷进 AFS
make sign && make img
```

## 系统内校验

```
$ aup p1.aup
  包     AUP1  ver 0x0101  build 8  体 16352 字节  CRC32 a5453616
  EX3    与本机一致，可安装（包 [59, 94, 49, 1f, ac, e5, 06, 80, cf, 53, dc, 00]）
  CRC    通过（实算 a5453616，16352 字节）
  结论   这个包可以交给 update 安装
```

`aup` 只做只读校验：魔数、版本、构建号、长度、CRC32、EX3 前 12 字节。
通过之后交给 `update`（A/B 槽）落地，失败自动回滚到 A 槽。

## 判据（写死在代码里）

| 检查 | 不符时的行为 |
|---|---|
| 魔数 `AUP1` | 直接拒绝，打印实际前 4 字节 |
| 体长 `body_size` == 文件长度 - 28 | 拒绝 |
| `crc32(body)` == 头里的 CRC32 | 拒绝 |
| EX3 前 12 字节 == 本机 | 拒绝（提示"换一台机器生成的包"）|

包体超过 512 KiB 时 `aup` 只验头，完整 CRC 交给刷机工具（避免把大镜像读进内核堆）。

## 网络通道（UPD-1）

补丁不必再靠镜像自带，`update fetch` 直接从 HTTP 取：

```bash
update fetch 10.0.2.2:9999/p1.aup   # 下载 → 验 AUP1 → 存盘 → 登记
update apply                       # 切 B 槽
update                             # 看槽状态与上次状态
```

判据和本地 `aup` 一致：魔数 `AUP1`、版本/构建、`body_size` 与真实长度、body CRC32、
EX3 前 12 字节；任一不过就只打印原因，不写盘也不登记。下载缓冲 64 KiB，
AUP 超过这个尺寸会被判"收满缓冲"而拒绝（不静默截断）。

> 说明：`update apply` 目前只写 `boot.conf` 的槽标记；引导器仍以内嵌镜像启动，
> 从盘上按槽拼 `kernel.0..n` 是 BOARD-6，做完那一步重启才会真的换内核。

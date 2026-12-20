# 墨匣 MPK 在 Aster OS 上（ASP 适配）

墨匣（moxxia-mpk）是漫画 / 扫描件归档格式：页面图像 + 容器索引 + 多重校验，
规范见 `spec/MPK-1.0.md`（上游 MIT）。这里说明它怎么落到 Aster OS 的 `.asp` 应用包里。

## 1. 打包成 .asp

`user/mpk.c` 编成 ELF 后由 `tools/mkapp.py` 封成 `mpk.asp`：

```
kernel/src 之外的构建链
  user/mpk.c → build/user/mpk.elf → build/apps/mpk.asp
  头 32B：ASPA | ver=1 | ELF 偏移=32 | ELF 长度 | UTF-8 显示名「墨匣 MPK」
```

`.asp` 只是外壳，运行时由内核 `launch` 装载里面的 EL0 ELF，参数串写在用户数据段高处
（`ast_exec_arg` / `__ast_args`）。

## 2. 底层改动（这次一起落地的）

| 位置 | 改动 | 为什么 |
|---|---|---|
| `kernel/src/afs.rs` | inode 增加单级间接块（1024 项），单文件上限 40 KiB → 约 4.1 MiB | 墨匣卷动辄数百 KB，旧 AFS v0 存不进去 |
| `tools/mkafs.py` | 超过 10 块的文件自动分配间接块并记账 | 打包器与内核两侧布局一致 |
| `kernel/src/task.rs` | 应用装载缓冲 32 KiB → 256 KiB，超限时给明确错误 | 36 KB 的 `mpk.asp` 原来被静默截断成「ASPA 头越界」 |
| `kernel/src/shell.rs` | 新增 `csum <文件>`，流式 SHA-256 | 校验大文件不用整份读进内存 |

间接块本身也走块缓存，所以反复读同一段不会每次都打盘；文件仍按 4 KiB 块寻址，
`read_at` 逐块取，多大文件都不吃内存。

## 3. 工具能力

```
launch mpk info   demo.mpk        # 版本、标志、页数、各区间偏移、头部 CRC
launch mpk pages  demo.mpk        # 逐页 page_id / 尺寸 / dpi / 编码 / 数据块长度
launch mpk verify demo.mpk        # 头部 CRC + 尾部 + 索引 + 逐页 CRC32 + 全文件 SHA-256
launch mpk head   demo.mpk 2 16   # 第 2 页开头 16 字节（看 JPEG/PNG 魔数）
```

`verify` 的处理顺序和规范一致：

1. 头部 `header_crc32`（覆盖 0..59）；
2. 尾部 40B `MPKF`：位置 `文件尾 - 168`，`footer_crc32` 覆盖 0..35，索引指针要和头部一致；
3. 索引：`MPKI` + 条目数 + 条目长度（40 / 72），长度必须等于 `16 + entrysz × n`；
4. 逐页 `crc32`：索引一个顺序句柄、数据一个顺序句柄，两边只往前走；去重页指回前面时另开句柄跳过去；
5. 全文件 SHA-256：主头与尾副本里的 32B `file_sha256` 字段都按 0 参与计算。

实测样张 `examples/mpk/demo.mpk`（4 页，55 487 B）在 Aster OS 里四项校验全通过，
全文件哈希与上游 `mpkbuild verify` 在桌面端算出的
`3030363e67bade5abb8f37de13ed670dc0a3e0917497f2df9761c3f1248b2384` 一致。

## 4. 已知限制（写清楚，不装作有）

- **不做整页渲染**：MPK 的页是 baseline JPEG（或 WebP/PNG/RAW），Aster 用户态没有 JPEG 解码器，
  128 KiB 用户堆也放不下一页 2000px × 3B。渲染要么把解码放内核，要么先扩用户堆，属于下一阶段。
- **不支持 lseek**：AsterLibc 只有顺序 `read`，所以"跳到索引"就是读掉前面的字节。
  在 4.1 MiB 单文件上限内可接受；再大的卷需要给 `vfs` 加 `seek`。
- **导出页面受限**：`vfs` 写文件是"整份缓冲后落盘"，上限 40 KiB（`VFS_CAP`），
  大多数 JPEG 页超过这个尺寸，因此这一版只做校验与元数据，不写回文件。
- **AFS v0 → v1 是磁盘格式升级**：旧镜像里的 inode 第 60..63 字节原本写 0，
  新内核把 0 解释为"没有间接块"，所以旧盘能直接读；新盘上的大文件旧内核读不了。

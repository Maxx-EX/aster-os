# 引导器（Aster Boot）单独发布

## 为什么拆出去

以前的发布介质把引导器和内核缠在一起：ISO 里放 `aster-boot.elf`，SD 镜像的 FAT 启动分区里放的是"引导器改名成的 kernel8.img"，引导器自己还内嵌一份内核 payload 兜底。结果是**换引导器就得重做整盘**，出问题也分不清是引导器旧还是内核旧。

1.0.14 起彻底分开：

| 东西 | 放在哪 | 怎么更新 |
| --- | --- | --- |
| 引导器 Aster Boot v0.2 | 独立资产 `aster-boot-<版本>-arm64.tar.gz`；SD 卡的 FAT 启动分区里是单个文件 `aster-boot.bin` | `tools/flash_boot.py` 只覆盖这一个文件 |
| 内核 | AsterFS 数据分区的 `kernel.0 / kernel.1 …`（引导器按序号拼接载入） | 重打数据盘 `make img`，或用 `pkg` 更新 |
| 用户程序 / 文档 / 示例 | 同一个 AsterFS 分区 | 随时改，不用碰引导器 |

ISO 里现在只有 `boot/kernel8.img`（内核载荷）、`disk/aster-data.img` 和工具，**没有任何引导器二进制**；SD 镜像的引导器是启动分区里一个普通文件，不再"焊"在镜像结构里。

## 拿和刷

```sh
# 发行包里
tar xzf aster-boot-1.0.14-arm64.tar.gz
# 里面：aster-boot-virt.elf（QEMU -kernel 用）
#       aster-boot-rpi3.bin（树莓派用）
#       SHA256SUMS / VERSION / tools/flash_boot.py

# 看 SD 卡里现在是哪一版引导器
python3 tools/flash_boot.py --list --image aster-os-1.0.14-sdcard.img

# 只换引导器，不碰数据分区
sudo python3 tools/flash_boot.py --device /dev/sdX1 \
     --boot aster-boot-rpi3.bin --yes

# 备份旧引导器
python3 tools/flash_boot.py --device /dev/sdX1 --dump boot-old.bin
```

`flash_boot.py` 写完会重新读出来算 SHA-256 比对，并检查 `config.txt` 里的 `kernel=aster-boot.bin` 没被改坏。

## 引导器这一版修掉的底层问题

`boot/linker.ld` 的 64 KiB 引导栈，栈顶正好落在 `ASTER_KERNEL_ADDR = 0x40200000` 上方 4 KiB。内核从盘上按 `kernel.0..n` 载入时把这段栈覆盖掉，`afsro_read_file` 栈上的 inode 被内核指令字冲掉，表现为：

```
[AFS]  kernel.0  40960 字节
[BLK] 设备返回错误 lba0x6a81900fa
```

然后引导器静默退回内嵌 payload —— 也就是说，盘上的内核其实一直没被用上。

修法：栈缩到 32 KiB（栈顶 `0x401f9000`，留 28 KiB 余量），`read_block` 增加块号越界检查，`[BOOT] 从磁盘镜像启动` 现在是真的从盘上启动。

## 校验链没变

引导器仍然做三级校验：L1 SHA-256 完整性、L2 HMAC 真实性、L3 EX3 链绑定；信任根优先取盘上的 `manifest.txt`（签名工具签发），盘上没有才用内嵌值。

## 1.0.14 的两处硬改动

- **内核载入地址 `0x40200000` → `0x40400000`**：引导器内嵌 payload 加上根证书包后长到 `0x4020 5xxx`，与内核载入地址撞车（表现是 `bootinfo magic 不正确: 0x5280040f52800410`，然后黑屏）。上移 2 MiB 后引导器本体与内核之间留出 2 MiB 空隙。改一处不算数，得同步 `Makefile KERN_BASE`、`kernel/src/linker.ld`、`boot/board.h`、`user/fault.S`。
- **盘上引导不再回退内嵌镜像**：引导栈从 64 KiB 收到 32 KiB（栈顶原来正好压在 `ASTER_KERNEL_ADDR` 上面 4 KiB），`read_block` 加块号越界检查。盘上 `kernel.0..n` 缺段或校验失败会直接停在引导器，不会偷偷用旧的内嵌内核启动。

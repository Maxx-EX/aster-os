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

## 1.0.15：树莓派也不再内嵌内核

1.0.14 只做到 virt 那条线外置，树莓派的 `kernel8.img` 仍是"引导器 + 内嵌内核"。根因是引导器只有 virtio-blk，没有 SD 驱动，读不到卡上的 AsterFS。

1.0.15 补上了 `boot/sd.c`（SDHCI 轮询 PIO 单块读：CMD0/8/55/41/2/3/9/7/16/17，400 kHz 起卡后切工作时钟）：

- `boot/board.h` 加 `ASTER_EMMC_BASE`：Pi 3B `0x3F300000`（EMMC）、Pi 4/5 `0xFE340000`（EMMC2），QEMU virt 为 0 表示没有。
- `boot/blk.c` 在 virtio-blk 找不到时回退到 SDHCI，`blk_read` 按 512 字节扇区循环拼出 4 KiB 块，上层 `afsro` 完全不用改。
- `boot/afsro.c` 原来只认 AsterDisk 头（ADSK + 扇区 1 分区表）；SD 卡扇区 0 是 MBR，所以新增 `try_mbr()`：读 `0x55AA` 签名，扫 4 个分区项取 type `0x83`（也认 `0xAF/0x7F`），p2 的 LBA0 直接当 AFS 超级块。
- `make sdcard` 改成先按 rpi3 签名并 `make img`（否则 AFS 里装的是 virt 内核，L1 必失败），再用 `boot-disk` 出纯引导 ELF，`objcopy` 成 `kernel8.img`（24 KB）；新增 `make rpi3-boot-disk` 单独出这份 ELF。

QEMU raspi3b 实测（`-drive if=sd`）：

```
[SD] 就绪 rca=0x4567 sectors=0x200000
[BLK] SD 卡扇区数 0x200000
[AFS] AsterFS 挂上 2047 块 x 4 KiB
[BOOT] 本引导器不内嵌内核，启动源只能来自磁盘
[BOOT] 从磁盘读内核（分段拼接） 1565984 bytes
  L1 完整性 SHA-256 : PASS
  结论 : TRUSTED / 允许启动
[BOOT] 从磁盘镜像启动 → Entry @ 0x800000 → Aster 1.0.15 ARM64
```

即：FAT 启动分区里只有一个 24 KB 的引导器，内核、清单、用户程序全在 AsterFS 分区。

### 验证时的一个坑（QEMU 不是真机）

`build/kernel8.img` 是 `objcopy -O binary` 出的扁平二进制，真机由 VideoCore 固件把它原样落到 `0x80000` 再跳进去。但 **QEMU raspi3b 的 `-kernel` 不接受裸二进制**：它按 ELF / arm64 Linux Image 头解析，认不出来就既不报错也不跳转（CPU 停在片内 boot ROM `0x300`，串口全静默）。

所以 QEMU 里验证请用 ELF：

```
qemu-system-aarch64 -M raspi3b -m 1G -smp 4 \
  -kernel build/aster-boot-rpi3-disk.elf \
  -drive if=sd,format=raw,file=build/aster-sdcard.img -serial stdio -display none
```

ELF 和 bin 是同一份代码（`objcopy` 只是去掉 ELF 头），真机仍然只放 `kernel8.img`（24,580 B）。

# 树莓派一键刷入

Aster OS 1.0.5 提供两套刷写入口：

- 图形页面：`python3 tools/flash_pi.py --gui`
- 命令行：`python3 tools/flash_pi.py --image <镜像> --device <磁盘> --yes --verify`

## 镜像布局

`make sdcard` 生成 1024 MiB 的 `build/aster-sdcard.img`：

| 分区 | 起始扇区 | 大小 | 类型 | 内容 |
|---|---:|---:|---:|---|
| p1 | 2048 | 64 MiB | `0x0C` FAT32 | `kernel8.img`、`config.txt`、树莓派固件、`flash_pi.py` |
| p2 | 133120 | 959 MiB | `0x83` Linux/AsterFS | 从 `build/aster.img` 跳过 ADSK 头 2 个扇区后写入，p2 LBA0 即 AFS 超级块 |

MBR 可被树莓派固件识别；p1 是启动分区，p2 留给 AsterFS。内核侧 `disk::mbr_probe()` 会跳过 FAT32 启动分区，把 `0x83/0xAF` 识别为 AsterFS 数据分区。

## QEMU 快速验证（无需真机）

```sh
make run-rpi3
```

该目标会构建 `build/aster-sdcard.img`，然后用 QEMU `raspi3b` 启动。串口出现 `Aster 内核已接管` 后可输入：

```text
disk
df
cache
ls
help
```

已验证的关键日志包括：

```text
[SD] 就绪 rca=0x4567 sectors=2097152
[BLK] SDHCI 块设备已就绪  2097152 扇区 / 1024 MiB
[SD-RD] 首块读取成功 lba=0 first=00000000
  AsterFS  2047 块 × 4 KiB = 8188 KiB，空闲 1562 块
  分区 1 : asterfs  LBA 133120+1964032  类型 131
```

也可以手动运行：

```sh
qemu-system-aarch64 -M raspi3b -m 1G \
  -kernel build/aster-boot.elf \
  -drive if=sd,format=raw,file=build/aster-sdcard.img \
  -serial stdio -display none -monitor none
```

QEMU 中退出用 `Ctrl+A X`；`halt` 命令在部分 QEMU 机型上不会自动结束进程，必要时用 `timeout` 或关闭终端。

## 命令行模式

```sh
# 列出本机可写磁盘
python3 tools/flash_pi.py --list

# 写入并回读校验（Linux）
sudo python3 tools/flash_pi.py \
  --image dist/aster-os-1.0.5-sdcard.img.xz \
  --device /dev/sdX \
  --yes --verify

# 只演练，不写盘
python3 tools/flash_pi.py --image dist/aster-os-1.0.5-sdcard.img.xz \
  --device /dev/sdX --dry-run
```

支持 `.img`、`.xz`、`.gz`、`.bz2`、`.zst` 解压流。Linux 写入层使用 `dd`，macOS 使用 `sudo dd` / `rdisk`；`--verify` 会把解压后的镜像流与目标盘分块比较。

## 图形模式

```sh
python3 tools/flash_pi.py --gui
```

界面提供镜像选择、磁盘刷新、回读校验、写入进度、二次确认和后台线程写入。图形模式与 CLI 共用同一套写入/校验层。

## 手工写入

```sh
xz -d -c dist/aster-os-1.0.5-sdcard.img.xz | sudo dd of=/dev/sdX bs=4M status=progress conv=fsync
sync
```

写入后把 SD 卡插入树莓派 3B/3B+/4B，串口参数为 `115200 8N1`。

## 当前边界

- Windows 原生物理盘写入尚未实现；GUI 可启动，但 Windows 写入路径会明确提示需要管理员 raw 写入工具。
- 主机侧镜像、MBR 双分区、CLI/GUI 刷写和回读校验已完成。
- QEMU `raspi3b` 已验证 CMD17 单块读、1GiB SDSC 字节地址寻址、MBR p2 探测、AsterFS 超级块 CRC 与 `df/cache/disk` 读取；`make run-rpi3` 可直接复现。
- 真实树莓派 3B/3B+/4B 的 SDHCI/SDIO、BCM43438 WiFi、固件和 WPA2 链路仍需上机验证；QEMU 成功不等同真机已验证。

# 树莓派一键刷入

Aster OS 1.0.2 提供两套刷写入口：

- 图形页面：`python3 tools/flash_pi.py --gui`
- 命令行：`python3 tools/flash_pi.py --image <镜像> --device <磁盘> --yes --verify`

## 镜像布局

`make sdcard` 生成 1024 MiB 的 `build/aster-sdcard.img`：

| 分区 | 起始扇区 | 大小 | 类型 | 内容 |
|---|---:|---:|---:|---|
| p1 | 2048 | 64 MiB | `0x0C` FAT32 | `kernel8.img`、`config.txt`、树莓派固件、`flash_pi.py` |
| p2 | 133120 | 959 MiB | `0x83` Linux/AsterFS | 从 `build/aster.img` 跳过 ADSK 头 2 个扇区后写入，p2 LBA0 即 AFS 超级块 |

MBR 可被树莓派固件识别；p1 是启动分区，p2 留给 AsterFS。内核侧 `disk::mbr_probe()` 会跳过 FAT32 启动分区，把 `0x83/0xAF` 识别为 AsterFS 数据分区。

## 命令行模式

```sh
# 列出本机可写磁盘
python3 tools/flash_pi.py --list

# 写入并回读校验（Linux）
sudo python3 tools/flash_pi.py \
  --image dist/aster-os-1.0.2-sdcard.img.xz \
  --device /dev/sdX \
  --yes --verify

# 只演练，不写盘
python3 tools/flash_pi.py --image dist/aster-os-1.0.2-sdcard.img.xz \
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
xz -d -c dist/aster-os-1.0.2-sdcard.img.xz | sudo dd of=/dev/sdX bs=4M status=progress conv=fsync
sync
```

写入后把 SD 卡插入树莓派 3B/3B+/4B，串口参数为 `115200 8N1`。

## 当前边界

- Windows 原生物理盘写入尚未实现；GUI 可启动，但 Windows 写入路径会明确提示需要管理员 raw 写入工具。
- 主机侧镜像、MBR 双分区、CLI/GUI 刷写和回读校验已完成。
- 内核 SDHCI 控制器初始化、卡识别和 MBR 分区探测已接入；QEMU `raspi3b` 的 SD 数据读路径仍在做最后验证，不能把“镜像可写”误报成“真机已验证挂载 AFS”。

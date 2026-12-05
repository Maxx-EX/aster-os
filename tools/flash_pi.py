#!/usr/bin/env python3
"""Aster OS 树莓派一键刷入工具（CLI + Tk GUI）。

CLI:
  python3 tools/flash_pi.py --list
  sudo python3 tools/flash_pi.py --image build/aster-sdcard.img --device /dev/sdX --yes --verify
  python3 tools/flash_pi.py --gui

GUI:
  python3 tools/flash_pi.py --gui

安全策略：
  * 不指定 --device 时只列盘，不写；
  * CLI 必须显式 --yes；GUI 必须二次确认；
  * 写入前检查镜像大小 <= 磁盘大小；
  * Linux 自动尝试卸载分区，macOS 用 diskutil，Windows 给出管理员/磁盘管理提示。
"""
from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

SYSTEM = platform.system()


def run(cmd, check=True, capture=True, input_text=None):
    return subprocess.run(
        cmd, check=check, text=True, input=input_text,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )


def human(n: int) -> str:
    f = float(n)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if f < 1024 or unit == "TiB":
            return f"{f:.1f} {unit}"
        f /= 1024
    return f"{n} B"


def list_disks() -> list[dict]:
    disks: list[dict] = []
    if SYSTEM == "Linux":
        try:
            out = run(["lsblk", "-J", "-b", "-o",
                       "NAME,SIZE,TYPE,MOUNTPOINT,MODEL,RM,RO,TRAN"]).stdout
            data = json.loads(out)
            for d in data.get("blockdevices", []):
                if d.get("type") != "disk":
                    continue
                mounts = []
                for p in d.get("children", []):
                    if p.get("mountpoint"):
                        mounts.append(p["mountpoint"])
                disks.append({
                    "device": "/dev/" + d["name"],
                    "size": int(d.get("size", 0)),
                    "model": d.get("model") or d.get("tran") or "未知磁盘",
                    "removable": bool(d.get("rm", 0)),
                    "mounts": mounts,
                })
        except (FileNotFoundError, subprocess.CalledProcessError, json.JSONDecodeError):
            pass
    elif SYSTEM == "Darwin":
        try:
            out = run(["diskutil", "list", "-plist"]).stdout
            data = plist_loads(out)
            for name, info in data.get("AllDisksAndPartitions", {}).items() if isinstance(data.get("AllDisksAndPartitions"), dict) else []:
                pass
            # diskutil list -plist 的结构在不同 macOS 版本有差异，保守解析 AllDisks
            for dev in data.get("AllDisks", []):
                info = data.get("AllDisksAndPartitions", {}).get(dev, {})
                disks.append({
                    "device": dev,
                    "size": int(info.get("Size", 0)),
                    "model": info.get("DeviceIdentifier", dev),
                    "removable": "external" in str(info.get("Content", "")).lower(),
                    "mounts": [],
                })
        except Exception:
            pass
    elif SYSTEM == "Windows":
        try:
            ps = ("Get-Disk | Select-Object Number,FriendlyName,Size,BusType | "
                  "ConvertTo-Json -Compress")
            out = run(["powershell", "-NoProfile", "-Command", ps]).stdout
            data = json.loads(out or "[]")
            if isinstance(data, dict):
                data = [data]
            for d in data:
                disks.append({
                    "device": f"\\\\.\\PhysicalDrive{d['Number']}",
                    "size": int(d.get("Size", 0)),
                    "model": d.get("FriendlyName", "磁盘"),
                    "removable": str(d.get("BusType", "")).lower() in ("usb", "sd"),
                    "mounts": [],
                })
        except Exception:
            pass
    return disks


def plist_loads(text: str):
    # 不引入 plistlib 之外的依赖；macOS 自带 Python 也有 plistlib。
    import plistlib
    return plistlib.loads(text.encode())


def unmount_device(device: str, log=print) -> None:
    if SYSTEM == "Linux":
        base = device.rstrip("0123456789")
        for part in (device, base + "1", base + "2", base + "p1", base + "p2"):
            if os.path.exists(part):
                try:
                    run(["udisksctl", "unmount", "-b", part], check=False)
                    log(f"已请求卸载 {part}")
                except FileNotFoundError:
                    run(["umount", part], check=False)
    elif SYSTEM == "Darwin":
        run(["diskutil", "unmountDisk", "force", device], check=False)
    elif SYSTEM == "Windows":
        log("Windows 下请先在磁盘管理中确认盘符，刷写工具会直接写物理盘。")


def decompressor(image: Path):
    suffix = image.suffix.lower()
    table = {
        ".xz": ["xz", "-dc"],
        ".gz": ["gzip", "-dc"],
        ".bz2": ["bzip2", "-dc"],
        ".zst": ["zstd", "-dc"],
    }
    return table.get(suffix)


def uncompressed_size(image: Path):
    """best-effort 取解压后大小；取不到返回 None，不阻止写入。"""
    dec = decompressor(image)
    if not dec:
        return image.stat().st_size
    try:
        if image.suffix.lower() == ".xz":
            out = run(["xz", "-l", "--robot", str(image)], check=False).stdout
            for line in out.splitlines():
                cols = line.split()
                if len(cols) >= 3 and cols[0] == image.name:
                    return int(cols[2])
        if image.suffix.lower() == ".gz":
            with open(image, "rb") as f:
                f.seek(-4, 2)
                return int.from_bytes(f.read(4), "little")
        if image.suffix.lower() == ".zst":
            out = run(["zstd", "-l", str(image)], check=False).stdout
            for line in out.splitlines():
                if image.name in line:
                    nums = re.findall(r"\d+(?:\.\d+)?\s*[KMGT]?B", line)
                    # zstd -l 列格式随版本变化，只做尽力解析
                    pass
    except Exception:
        return None
    return None


def verify_image(image: Path, device: str, log=print) -> bool:
    dec = decompressor(image)
    log("回读校验：逐块比较解压后的镜像与目标盘 ...")
    try:
        if dec:
            proc = subprocess.Popen(dec + [str(image)], stdout=subprocess.PIPE)
            dev = open(device, "rb")
            try:
                while True:
                    a = proc.stdout.read(1 << 20)
                    b = dev.read(1 << 20)
                    if a != b:
                        log("校验失败：目标盘内容与镜像不一致")
                        return False
                    if not a:
                        break
                rc = proc.wait()
                if rc != 0:
                    log(f"解压校验失败，退出码 {rc}")
                    return False
            finally:
                dev.close()
        else:
            with open(image, "rb") as src, open(device, "rb") as dst:
                while True:
                    a = src.read(1 << 20)
                    b = dst.read(1 << 20)
                    if a != b:
                        log("校验失败：目标盘内容与镜像不一致")
                        return False
                    if not a:
                        break
        log("校验通过：写入内容与镜像一致")
        return True
    except PermissionError:
        log("校验失败：权限不足，请用 sudo/管理员运行")
        return False
    except FileNotFoundError:
        log(f"校验失败：找不到设备 {device}")
        return False


def write_image(image: Path, device: str, verify: bool, log=print, progress=None) -> bool:
    size = uncompressed_size(image)
    disks = {d["device"]: d for d in list_disks()}
    if device not in disks:
        log(f"警告：当前磁盘列表里没有 {device}，仍继续尝试。")
    elif size is not None and size > disks[device]["size"]:
        log(f"失败：镜像 {human(size)} 大于目标盘 {human(disks[device]['size'])}")
        return False
    elif size is None:
        log("提示：未能预读压缩镜像大小，写入时若空间不足 dd 会报错。")

    unmount_device(device, log)
    log(f"开始写入 {image} → {device}（解压后约 {human(size or image.stat().st_size)}）")
    dec = decompressor(image)
    if SYSTEM == "Linux":
        if dec:
            decp = subprocess.Popen(dec + [str(image)], stdout=subprocess.PIPE)
            dd = subprocess.Popen(
                ["dd", "of=" + device, "bs=4M", "conv=fsync", "status=progress"],
                stdin=decp.stdout, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            )
            decp.stdout.close()
        else:
            src = open(image, "rb")
            dd = subprocess.Popen(
                ["dd", "of=" + device, "bs=4M", "conv=fsync", "status=progress"],
                stdin=src, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            )
        for line in dd.stdout:
            line = line.strip()
            if line:
                log(line)
        rc = dd.wait()
        if dec:
            dec_rc = decp.wait()
        else:
            src.close()
        if rc != 0 or (dec and dec_rc != 0):
            log(f"dd 失败，退出码 {rc}")
            return False
    elif SYSTEM == "Darwin":
        raw = device.replace("/dev/disk", "/dev/rdisk")
        if dec:
            cmd = f"{' '.join(dec)} {subprocess.list2cmdline([str(image)])} | sudo dd of={raw} bs=4m"
            rc = subprocess.run(["bash", "-lc", cmd]).returncode
        else:
            rc = subprocess.run(["sudo", "dd", f"if={image}", f"of={raw}", "bs=4m"]).returncode
        if rc != 0:
            log(f"dd 失败，退出码 {rc}")
            return False
    elif SYSTEM == "Windows":
        log("Windows 命令行写入需要管理员权限与 raw 写入工具；建议使用 --gui。")
        return False
    else:
        log(f"不支持的系统：{SYSTEM}")
        return False

    if verify and not verify_image(image, device, log):
        return False
    log("刷写完成。可安全弹出 SD 卡。")
    if SYSTEM == "Linux":
        run(["udisksctl", "power-off", "-b", device], check=False)
    elif SYSTEM == "Darwin":
        run(["diskutil", "eject", device], check=False)
    return True

def cli(args) -> int:
    if args.list:
        disks = list_disks()
        if not disks:
            print("没有枚举到磁盘（Linux 可装 util-linux，macOS/Windows 需权限）。")
            return 1
        print(f"{'设备':<22}{'容量':>10}  {'类型':<8} 型号/挂载")
        for d in disks:
            kind = "可移动" if d["removable"] else "固定"
            extra = ",".join(d["mounts"]) or d["model"]
            print(f"{d['device']:<22}{human(d['size']):>10}  {kind:<8} {extra}")
        return 0
    if not args.image or not args.device:
        print("CLI 用法：flash_pi.py --image <img> --device /dev/sdX --yes [--verify]")
        return 2
    if not Path(args.image).exists():
        print(f"找不到镜像：{args.image}")
        return 1
    if not args.yes and not args.dry_run:
        print("危险操作：必须加 --yes 才会真正写入。先 --list 确认设备。")
        return 2
    if args.dry_run:
        print(f"[dry-run] 将把 {args.image} 写入 {args.device}，verify={args.verify}")
        return 0
    ok = write_image(Path(args.image), args.device, args.verify)
    return 0 if ok else 1


def gui() -> int:
    import tkinter as tk
    from tkinter import filedialog, messagebox, ttk

    root = tk.Tk()
    root.title("Aster OS · 树莓派一键刷入")
    root.geometry("720x520")
    root.configure(bg="#101318")
    style = ttk.Style()
    try:
        style.theme_use("clam")
    except tk.TclError:
        pass
    style.configure("TLabel", background="#101318", foreground="#dce3ea")
    style.configure("TButton", background="#243a5e", foreground="#ffffff", padding=8)
    style.configure("TCombobox", fieldbackground="#1b1f26", background="#1b1f26")

    img_var = tk.StringVar()
    dev_var = tk.StringVar()
    verify_var = tk.BooleanVar(value=True)
    status = tk.StringVar(value="选择 Aster SD 镜像与目标 SD 卡")

    def refresh_devices():
        disks = list_disks()
        values = [f"{d['device']}  {human(d['size'])}  {d['model']}" for d in disks]
        dev_box["values"] = values
        if values:
            dev_box.current(0)
        status.set(f"发现 {len(disks)} 块磁盘；请仔细确认设备名")

    def choose_image():
        p = filedialog.askopenfilename(title="选择 Aster SD 镜像",
                                       filetypes=[("SD 镜像", "*.img *.xz *.gz"), ("所有文件", "*.*")])
        if p:
            img_var.set(p)

    def log(msg):
        log_box.insert("end", msg + "\n")
        log_box.see("end")
        root.update_idletasks()

    def do_write():
        image = img_var.get().strip()
        dev = dev_var.get().split("  ")[0].strip()
        if not image or not Path(image).exists():
            messagebox.showerror("缺少镜像", "请先选择有效的 .img 镜像。")
            return
        if not dev:
            messagebox.showerror("缺少设备", "请选择目标 SD 卡。")
            return
        if not messagebox.askyesno("最后确认", f"将覆盖 {dev} 上的全部数据！\n\n镜像：{image}\n\n确定继续？"):
            return
        write_btn.config(state="disabled")
        progress.start(12)
        status.set("正在写入，请勿拔卡 ...")

        def worker():
            try:
                ok = write_image(Path(image), dev, verify_var.get(), log=log)
                root.after(0, lambda: status.set("完成" if ok else "失败，看日志"))
                if ok:
                    root.after(0, lambda: messagebox.showinfo("完成", "刷写与校验完成，可以安全弹出 SD 卡。"))
            finally:
                root.after(0, lambda: (progress.stop(), write_btn.config(state="normal")))

        threading.Thread(target=worker, daemon=True).start()

    pad = {"padx": 14, "pady": 8}
    tk.Label(root, text="Aster OS 树莓派刷入器", font=("Sans", 18, "bold")).pack(anchor="w", **pad)
    row1 = tk.Frame(root, bg="#101318"); row1.pack(fill="x", **pad)
    tk.Entry(row1, textvariable=img_var, bg="#1b1f26", fg="#dce3ea", relief="flat").pack(side="left", fill="x", expand=True)
    tk.Button(row1, text="选择镜像", command=choose_image).pack(side="left", padx=(8, 0))
    row2 = tk.Frame(root, bg="#101318"); row2.pack(fill="x", **pad)
    tk.Label(row2, text="目标盘").pack(side="left")
    dev_box = ttk.Combobox(row2, textvariable=dev_var, width=58)
    dev_box.pack(side="left", padx=8, fill="x", expand=True)
    tk.Button(row2, text="刷新", command=refresh_devices).pack(side="left")
    tk.Checkbutton(root, text="写入后回读校验（推荐）", variable=verify_var,
                   bg="#101318", fg="#dce3ea", selectcolor="#1b1f26", activebackground="#101318").pack(anchor="w", padx=14)
    write_btn = tk.Button(root, text="开始刷入", command=do_write, bg="#2f6fed", fg="white",
                          font=("Sans", 12, "bold"), height=2)
    write_btn.pack(fill="x", padx=14, pady=10)
    progress = ttk.Progressbar(root, mode="indeterminate")
    progress.pack(fill="x", padx=14)
    tk.Label(root, textvariable=status, anchor="w", fg="#8fb8ff").pack(fill="x", padx=14)
    log_box = tk.Text(root, height=14, bg="#0b0e12", fg="#b8c2cc", relief="flat", font=("Monospace", 9))
    log_box.pack(fill="both", expand=True, padx=14, pady=10)
    refresh_devices()
    root.mainloop()
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="Aster OS 树莓派一键刷入工具")
    ap.add_argument("--image", help="SD 镜像路径（.img）")
    ap.add_argument("--device", help="目标块设备，如 /dev/sdX")
    ap.add_argument("--list", action="store_true", help="列出可用磁盘")
    ap.add_argument("--yes", action="store_true", help="CLI 真正写入（必须显式确认）")
    ap.add_argument("--verify", action="store_true", help="写入后回读比较")
    ap.add_argument("--dry-run", action="store_true", help="只检查参数，不写盘")
    ap.add_argument("--gui", action="store_true", help="打开图形界面")
    ap.add_argument("--version", action="store_true", help="显示版本")
    args = ap.parse_args()
    if args.version:
        print("Aster Pi Flasher 1.0.6")
        return 0
    if args.gui:
        return gui()
    return cli(args)


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""genicons.py —— 只生成 kernel/src/icons.rs（32×32 灰度线性图标）

和 genfont.py 的图标段同一套做法：4 倍画布画线，LANCZOS 缩到 32，
再量化成 4-bit（每行 16 字节）。区别是这里可以单独跑，不动字形表 ——
字形由 genfont.py 负责，改图标不该让整套字体跟着跳。

    python3 tools/genicons.py
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
N = 32
S = N * 4
LW = 8

# 顺序 = 设置导航 11 项 + dock 前 4 项。dock 用 terminal/cpu/wifi/globe，
# 设置用 info/display/shield/user/disk/update/power/widgets/monitor/package/doc。
ICONS = [
    "info", "display", "shield", "user", "disk", "update", "power",
    "widgets", "monitor", "package", "doc",
    "terminal", "cpu", "wifi", "globe", "gear",
]


def quantize(img):
    rows = []
    for yy in range(N):
        ba = bytearray(N // 2)
        for xx in range(N):
            v = img.getpixel((xx, yy))
            q = min(15, (v * 15 + 120) // 255)
            if xx % 2 == 0:
                ba[xx // 2] |= q << 4
            else:
                ba[xx // 2] |= q
        rows.append(bytes(ba))
    return rows


def icon_mask(name):
    img = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(img)
    cx = cy = S * 0.5

    if name == "terminal":
        d.line([(S * .26, S * .32), (S * .46, S * .50), (S * .26, S * .68)], fill=255, width=LW, joint="curve")
        d.line([(S * .50, S * .68), (S * .72, S * .68)], fill=255, width=LW)
    elif name == "cpu":
        d.rounded_rectangle([S * .26, S * .26, S * .74, S * .74], radius=S * .06, outline=255, width=LW)
        d.rounded_rectangle([S * .41, S * .41, S * .59, S * .59], radius=S * .03, outline=255, width=LW)
        for i in (.34, .5, .66):
            d.line([(S * i, S * .18), (S * i, S * .26)], fill=255, width=LW)
            d.line([(S * i, S * .74), (S * i, S * .82)], fill=255, width=LW)
            d.line([(S * .18, S * i), (S * .26, S * i)], fill=255, width=LW)
            d.line([(S * .74, S * i), (S * .82, S * i)], fill=255, width=LW)
    elif name == "wifi":
        cx, cy = S * .5, S * .64
        for r in (.15, .28, .41):
            rr = S * r
            d.arc([cx - rr, cy - rr, cx + rr, cy + rr], 215, 325, fill=255, width=LW)
        d.ellipse([cx - S * .04, cy - S * .04, cx + S * .04, cy + S * .04], fill=255)
    elif name == "globe":
        d.ellipse([S * .18, S * .18, S * .82, S * .82], outline=255, width=LW)
        d.ellipse([S * .36, S * .18, S * .64, S * .82], outline=255, width=LW)
        d.line([(S * .18, S * .50), (S * .82, S * .50)], fill=255, width=LW)
    elif name == "info":
        d.ellipse([S * .18, S * .18, S * .82, S * .82], outline=255, width=LW)
        d.line([(S * .5, S * .46), (S * .5, S * .68)], fill=255, width=LW)
        d.ellipse([S * .5 - S * .035, S * .28, S * .5 + S * .035, S * .35], fill=255)
    elif name == "display":
        d.rounded_rectangle([S * .14, S * .20, S * .86, S * .66], radius=S * .05, outline=255, width=LW)
        d.line([(S * .5, S * .66), (S * .5, S * .78)], fill=255, width=LW)
        d.line([(S * .34, S * .80), (S * .66, S * .80)], fill=255, width=LW)
    elif name == "shield":
        d.line([(S * .5, S * .12), (S * .82, S * .26), (S * .82, S * .52), (S * .5, S * .86),
                (S * .18, S * .52), (S * .18, S * .26), (S * .5, S * .12)], fill=255, width=LW)
        d.line([(S * .36, S * .50), (S * .46, S * .62), (S * .66, S * .38)], fill=255, width=LW, joint="curve")
    elif name == "user":
        d.ellipse([S * .34, S * .14, S * .66, S * .44], outline=255, width=LW)
        d.arc([S * .16, S * .48, S * .84, S * .96], 200, 340, fill=255, width=LW)
    elif name == "disk":
        d.ellipse([S * .16, S * .16, S * .84, S * .84], outline=255, width=LW)
        d.ellipse([S * .40, S * .40, S * .60, S * .60], outline=255, width=LW)
        d.line([(S * .7, S * .30), (S * .76, S * .24)], fill=255, width=LW)
    elif name == "update":
        d.arc([S * .18, S * .18, S * .82, S * .82], 30, 300, fill=255, width=LW)
        d.polygon([(S * .72, S * .62), (S * .92, S * .62), (S * .82, S * .84)], fill=255)
    elif name == "power":
        d.arc([S * .18, S * .24, S * .82, S * .88], 300, 240, fill=255, width=LW)
        d.line([(S * .5, S * .14), (S * .5, S * .46)], fill=255, width=LW)
    elif name == "widgets":
        for gx in (.16, .54):
            for gy in (.16, .54):
                d.rounded_rectangle([S * gx, S * gy, S * (gx + .30), S * (gy + .30)],
                                    radius=S * .05, outline=255, width=LW)
    elif name == "monitor":
        d.line([(S * .16, S * .30), (S * .16, S * .74)], fill=255, width=LW)
        d.line([(S * .16, S * .74), (S * .86, S * .74)], fill=255, width=LW)
        d.line([(S * .24, S * .62), (S * .40, S * .40), (S * .54, S * .58), (S * .70, S * .30),
                (S * .82, S * .44)], fill=255, width=LW, joint="curve")
    elif name == "package":
        d.polygon([(S * .5, S * .12), (S * .86, S * .30), (S * .86, S * .70), (S * .5, S * .88),
                   (S * .14, S * .70), (S * .14, S * .30)], fill=0, outline=255, width=LW)
        d.line([(S * .14, S * .30), (S * .5, S * .48), (S * .86, S * .30)], fill=255, width=LW)
        d.line([(S * .5, S * .48), (S * .5, S * .88)], fill=255, width=LW)
    elif name == "gear":
        r_out, r_in = S * .34, S * .13
        d.ellipse([cx - r_out, cy - r_out, cx + r_out, cy + r_out], outline=255, width=LW)
        for k in range(8):
            ang = k * 3.14159 / 4
            x1 = cx + r_out * 0.96 * math.cos(ang)
            y1 = cy + r_out * 0.96 * math.sin(ang)
            x2 = cx + r_out * 1.28 * math.cos(ang)
            y2 = cy + r_out * 1.28 * math.sin(ang)
            d.line([(x1, y1), (x2, y2)], fill=255, width=LW)
        d.ellipse([cx - r_in, cy - r_in, cx + r_in, cy + r_in], fill=255)
    elif name == "doc":
        d.line([(S * .30, S * .12), (S * .62, S * .12), (S * .78, S * .30), (S * .78, S * .88),
                (S * .30, S * .88), (S * .30, S * .12)], fill=255, width=LW)
        d.line([(S * .62, S * .12), (S * .62, S * .30), (S * .78, S * .30)], fill=255, width=LW)
        for yy in (.46, .58, .70):
            d.line([(S * .40, S * yy), (S * .68, S * yy)], fill=255, width=LW)
    else:
        raise SystemExit(f"没有这个图标：{name}")

    return quantize(img.resize((N, N), Image.LANCZOS))


def main():
    lines = ["// 由 tools/genicons.py 生成，勿手改。"]
    lines.append(f"pub const ICON_N: usize = {N};")
    lines.append(f"pub const ICON_COUNT: usize = {len(ICONS)};")
    for i, name in enumerate(ICONS):
        lines.append(f"pub const IC_{name.upper()}: usize = {i};")
    lines.append(f"pub static ICONS: [[u8; {N * N // 2}]; {len(ICONS)}] = [")
    for name in ICONS:
        flat = [b for r in icon_mask(name) for b in r]
        lines.append("    [" + " ".join(f"0x{b:02x}," for b in flat) + f"], // {name}")
    lines.append("];")
    out = ROOT / "kernel/src/icons.rs"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"icons.rs  {len(ICONS)} 个 32x32 图标 → {out.relative_to(ROOT)}")


if __name__ == "__main__":
    main()

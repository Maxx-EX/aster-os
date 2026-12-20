#!/usr/bin/env python3
"""把系统字体渲染成内核可用的点阵字模

输出两个文件（都入库，构建时不依赖本机字体）：
- kernel/src/font.rs    终端用：ASCII 8x16（JetBrains Mono）、汉字 16x16（Noto Sans CJK SC Medium）
- kernel/src/font_ui.rs 界面用：ASCII 10x16（Inter）

图标不在这里生成：kernel/src/icons.rs 由 tools/genicons.py 单独负责，
改图标不必重跑整套字形。

重新生成：python3 tools/genfont.py
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ASCII_W, ASCII_H = 8, 16
UI_W, UI_H = 10, 16
CJK_PX = 16

# DejaVu Sans Mono 的 p/g/y 在 8x16 里降部清楚；JetBrains Mono 的
# 双层 g 会被糊成一个 9，所以默认换掉，仍留作回退。
TERM_FONT = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/home/user/fonts/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/truetype/jetbrains/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
]
UI_FONT = [
    "/home/user/fonts/Inter.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
]
CJK_FONT = [
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc", 2),
    ("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc", 0),
]

CJK_CHARS = list("·×—‖←→、。一三上下不与且东丢两个中串临为主举么之也习了事二于互些交人仅仍从他代令以们件价任份优会传伪但位低住体何余作使供依侧便保信借值偏做停像允充先光免兜入全共关其具兼内再写冲准减几出分切列则创初别到制刷刻削前剩力加务动助勿包化区十升协单占卡印即历原去参又反发取受变口另只可右号各合同名后向否含启命和哈响商喊嗓器回因固图在地场址坐坑块型基塞填壁处备复外多够大太失头套好如始子字存学它安完定实容宽宿寄密察对导射小少就尾局层屏属崩嵌工左己已布希带帧帮常幕平并广序库应底度建开异弃式引张弱强归当录形影往径待很得循必忙快态性总恒恢息恰意成我或户所扁手才打执扫批找把抢报抬拆拒拟拷拼拿持挂指按捕换据掉排接控描握搬搭摆摘播支收改放故效数整文断新方无旦旧时明易星映是显普暂替最有服未本机杀权束条来极构枚果某染柔查标栈栏校样核根格桌检槽模次止正此步死残段母每比毫气求汉没沿法注派流测浏浮消深混清渐渲源滚满演点然照片版物特状独率环现理生用由画界留登白的盖盘目直相看真着知短码硬确碎碰示离种秒积移稀程空穿窗立端符第等答简算管类粒粗系索累繁约级纯纸纹线组细终经绑结绘给络绝统继绪续缓编网置翻者而能自致色节芒若英获落蓝虚行表被装西要覆见观规视览角解触言计认让议记许设访证识诊译试询该语说请读调负责败费赖走起超越足跑跨路跳踩转轮软载辑输辨边达过运返还这进远连述退送选逐通造逻遍道避那部都配释里重量针钥钮钱链锁错键镜长闭问闲间阈队阱防阴阵阶阻限陷隔障零需静非靠面页顶项顺须预频题首驱验高默鼠齐（），：；？–…↑↓≥─│└├●七万专丝严义乎乱亚亡亮什似你例修倍倒候假储儿元克八公六兵决况冷冻击函划刚删判剥剪副办功匹半卓危却卷卸厂压及双叠句台史吃吐吗吸呈告周呼品哨哪唯喂喘四团围国圆圈均坏域堆境增墨声壳夏天央奇媒宁守宏宜客室寸封将尖尝尺尽居展差干年废座弄弹律微心志念怎悬情想感慢懂懒截扇扩扰承抄投抗折抛抹抽拉拍拖拦择拽挑挡挪损探推提插摊摸撕撞操擦攒敏散敲族既日早昨晕景暗暮更月望期末术松板析林架柄树框案档桥植概殊毛水永池汰波洁洋洞活浪海涂淘淡渡温游溃溯滑滤激灰烁热焦父玻璃瓣申电略疑百监省眼瞎瞬矩石砂砍研础磁磨租称稍稳突窄竖笔签箭精素紧紫红绕绿缀缘缩缺老考耗联聚背脆脏脚脱脸至航芯花范莓藏融补裁裂裸觉订讲论词话详误谁谈象贝账贴贵资赶距跟踪身车轨轴轻较辅近适透递途速遇遮采金钟铺锯门闪闸阅附际降除险随隐隙集雨雾露音颗颜饰饱马驻骨魔黄黑齿尚糊")

ROOT = Path(__file__).resolve().parent.parent


def source_cjk():
    chars = set()
    # .html 也一起收：站内快照（kernel/src/site.html）里的字必须有字模，
    # 否则页面能开、字是空的。
    for pat in ("kernel/src/*.rs", "kernel/src/**/*.rs", "kernel/src/*.html"):
        for f in ROOT.glob(pat):
            if f.name in ("font.rs", "font_ui.rs", "icons.rs"):
                continue
            for ch in f.read_text(encoding="utf-8", errors="ignore"):
                if ord(ch) > 0x7f and ch not in "\n\r\t":
                    chars.add(ch)
    return chars


def pick(cands):
    for c in cands:
        p = c if isinstance(c, str) else c[0]
        if Path(p).exists():
            return c
    raise SystemExit("找不到字体：" + str(cands))


def quantize(img, w, h):
    """灰度图 → 4-bit 点阵，每行 w/2 字节"""
    rows = []
    for yy in range(h):
        ba = bytearray(w // 2)
        for xx in range(w):
            v = img.getpixel((xx, yy))
            q = min(15, (v * 15 + 120) // 255)
            if xx % 2 == 0:
                ba[xx // 2] |= q << 4
            else:
                ba[xx // 2] |= q
        rows.append(bytes(ba))
    return rows


def render(ch, font, w, h, baseline):
    """定宽格子：按墨迹居中，基线对齐"""
    img = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(img)
    bbox = d.textbbox((0, 0), ch, font=font)
    tw = bbox[2] - bbox[0]
    x = (w - tw) // 2 - bbox[0]
    # 统一按基线对齐：以前用 bbox[3]（墨迹底）会按每个字的降部各自上移，
    # 结果 p/g/y 的降部被裁掉，p 看起来像 P、g 像 9。
    y = baseline - font.getmetrics()[0]
    d.text((x, y), ch, fill=255, font=font)
    return quantize(img, w, h)


def render_cjk(ch, font, w, h):
    """汉字：两倍画布按墨迹裁剪再居中"""
    big = Image.new("L", (w * 2, h * 2), 0)
    d = ImageDraw.Draw(big)
    d.text((w // 2, h // 2), ch, font=font, fill=255)
    bbox = big.getbbox()
    if not bbox:
        return [bytes(w // 2) for _ in range(h)]
    crop = big.crop(bbox)
    cw, chh = crop.size
    if cw > w or chh > h:
        sc = min(w / cw, h / chh)
        crop = crop.resize((max(1, int(cw * sc)), max(1, int(chh * sc))), Image.LANCZOS)
        cw, chh = crop.size
    out = Image.new("L", (w, h), 0)
    out.paste(crop, ((w - cw) // 2, (h - chh) // 2))
    return quantize(out, w, h)


def main():
    term_path = pick(TERM_FONT)
    # 13px 时 JetBrains Mono 的双层 g 在 8x16 里糊成一个 9；降到 12px 让
    # g/p/q/y 的下伸环有足够像素，字形才认得出。
    term_font = ImageFont.truetype(term_path, 11)
    baseline = ASCII_H - 3

    ui_path = pick(UI_FONT)
    ui_font = ImageFont.truetype(ui_path, 13)
    ui_ascent = ui_font.getmetrics()[0]

    cjk_path, cjk_idx = pick(CJK_FONT)
    cjk_font = ImageFont.truetype(cjk_path, CJK_PX, index=cjk_idx)

    out = []
    out.append("// 由 tools/genfont.py 生成，勿手改。")
    out.append("// ASCII: JetBrains Mono 8x16 灰度；汉字: Noto Sans CJK SC Medium 16x16 灰度。")
    out.append(f"pub const ASCII_W: usize = {ASCII_W};")
    out.append(f"pub const ASCII_H: usize = {ASCII_H};")
    out.append(f"pub const CJK_W: usize = {CJK_PX};")
    out.append(f"pub const CJK_H: usize = {CJK_PX};")
    out.append("pub const ASCII_FIRST: u8 = 32;")
    out.append("pub const ASCII_LAST: u8 = 126;")
    out.append("pub static ASCII: [[u8; 64]; 95] = [")
    for code in range(32, 127):
        ch = chr(code)
        rows = render(ch, term_font, ASCII_W, ASCII_H, baseline)
        flat = " ".join(f"0x{b:02x}," for r in rows for b in r)
        out.append(f"    [{flat}], // '{ch}'" if code != 32 else f"    [{flat}], // space")
    out.append("];")
    cjk = sorted(set(CJK_CHARS) | source_cjk())
    out.append(f"pub static CJK_CHARS: [char; {len(cjk)}] = [")
    out.append("    " + ", ".join(f"'{c}'" for c in cjk))
    out.append("];")
    out.append(f"pub static CJK_BITS: [[u8; 128]; {len(cjk)}] = [")
    for c in cjk:
        rows = render_cjk(c, cjk_font, CJK_PX, CJK_PX)
        flat = [b for r in rows for b in r]
        out.append("    [" + " ".join(f"0x{b:02x}," for b in flat) + f"], // '{c}'")
    out.append("];")
    (ROOT / "kernel/src/font.rs").write_text("\n".join(out) + "\n", encoding="utf-8")

    ui = []
    ui.append("// 由 tools/genfont.py 生成，勿手改。")
    ui.append("// 界面 ASCII：Inter 13px，10x16 灰度，每字符 80 字节。汉字取 font.rs 的 16x16。")
    ui.append(f"pub const UI_W: usize = {UI_W};")
    ui.append(f"pub const UI_H: usize = {UI_H};")
    ui.append("pub static UI_ASCII: [[u8; 80]; 95] = [")
    ub = min(UI_H - 3, max(ui_ascent, 12))
    for code in range(32, 127):
        ch = chr(code)
        rows = render(ch, ui_font, UI_W, UI_H, ub)
        flat = " ".join(f"0x{b:02x}," for r in rows for b in r)
        ui.append(f"    [{flat}], // '{ch}'" if code != 32 else f"    [{flat}], // space")
    ui.append("];")
    (ROOT / "kernel/src/font_ui.rs").write_text("\n".join(ui) + "\n", encoding="utf-8")



if __name__ == "__main__":
    main()

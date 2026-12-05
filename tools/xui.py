#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""xui.py —— Aster 星芒 UI 语言（.xui）编译器。

  python3 tools/xui.py demo.xui -o build/demo.c
  python3 tools/xui.py demo.xui --check
  python3 tools/xui.py --lexicon

基础语法（一行一条，# 开头为注释）：
  window "标题" 640 420
  bg #0f141b
  card   X Y W H
  title  X Y "文字"
  text   X Y "文字" #9fb3c8
  button X Y W H "文字"
  list   X Y W "甲|乙|丙"
  footer Y

v1.0.6 扩展：label/divider/rect/input/checkbox/switch/slider/progress/tabs/
table/icon/image/hbox/vbox/grid/end/spacer，以及 padding/gap/align/flex 等布局词法。
容器内子控件坐标相对容器；hbox/vbox/grid 可自动流式排列。
"""

from __future__ import annotations

import argparse
import re
import shlex
import sys

try:
    from xing_lexicon import LEXICON_COUNT, by_family
except ImportError:  # 允许单独复制 xui.py 时仍可运行
    LEXICON_COUNT = 0
    by_family = lambda: {}

T = dict(bg="#0e131a", card="#161d27", border="#26313f", title="#e8f0fa",
         text="#9fb0c4", accent="#2f6fed", accent2="#2452b8",
         list="#1d2633", list_on="#27364a", foot="#6f8299")

CONTAINER_CMDS = {"hbox", "vbox", "grid"}
LAYOUT_PROPS = {
    "gap", "padding", "align", "flex", "weight", "wrap", "center", "left",
    "right", "top", "bottom", "fill", "fixed", "absolute", "relative", "row",
    "column", "stack", "radius", "border", "font", "color", "margin", "anchor",
    "width", "height", "visible", "enabled", "checked", "active", "value",
}


def color(v, d):
    if not v:
        return d
    if not re.fullmatch(r"#[0-9a-fA-F]{3}([0-9a-fA-F]{3})?", v):
        raise SystemExit("颜色写法不对：%s" % v)
    if len(v) == 4:
        v = "#" + "".join(c * 2 for c in v[1:])
    return v


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def _int(tokens, i, default=0):
    try:
        return int(tokens[i])
    except (IndexError, ValueError):
        return default


def _bool(v, default=False):
    if v is None:
        return default
    return str(v).lower() in ("1", "true", "on", "yes", "checked")


def parse_widget(cmd, t):
    """把一行控件解析成 (kind, nums, text, color, props)。"""
    props = {}
    if cmd in ("title", "text", "label"):
        return cmd, [_int(t, 1), _int(t, 2)], t[3] if len(t) > 3 else "", t[4] if len(t) > 4 else None, props
    if cmd == "button":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "", None, props
    if cmd == "list":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3)], t[4] if len(t) > 4 else "", None, props
    if cmd == "card":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], None, None, props
    if cmd == "footer":
        return cmd, [_int(t, 1)], None, None, props
    if cmd == "divider":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3)], None, t[4] if len(t) > 4 else T["border"], props
    if cmd == "rect":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], None, t[5] if len(t) > 5 else T["card"], {"radius": _int(t, 6, 0)}
    if cmd == "input":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "输入...", None, props
    if cmd in ("checkbox", "switch"):
        checked = _bool(t[6] if len(t) > 6 else None)
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "", None, {"checked": checked}
    if cmd == "slider":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "", None, {"value": max(0, min(100, _int(t, 6, 0)))}
    if cmd == "progress":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], None, None, {"value": max(0, min(100, _int(t, 5, 0)))}
    if cmd == "tabs":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "", None, {"active": _int(t, 6, 0)}
    if cmd == "table":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else "", None, {"rows": t[6] if len(t) > 6 else ""}
    if cmd in ("icon", "image"):
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], t[5] if len(t) > 5 else cmd, None, props
    if cmd == "spacer":
        return cmd, [_int(t, 1), _int(t, 2), _int(t, 3), _int(t, 4)], None, None, props
    return None


def parse(path):
    w, h, title, bg = 640, 420, "Aster UI", T["bg"]
    items = []
    stack = []
    meta = {}

    def add_item(item):
        if item is None:
            return
        kind, nums, text, col, props = item
        if not stack:
            items.append((kind, nums, text, col, props))
            return
        c = stack[-1]
        x, y = nums[0], nums[1]
        if c["kind"] in ("hbox", "vbox"):
            if x == 0 and y == 0:
                if c["kind"] == "hbox":
                    x = c["x"] + c["pad"] + c["fx"]
                    y = c["y"] + c["pad"]
                    c["fx"] += (nums[2] if len(nums) > 2 else 48) + c["gap"]
                else:
                    x = c["x"] + c["pad"]
                    y = c["y"] + c["pad"] + c["fy"]
                    c["fy"] += (nums[3] if len(nums) > 3 else 28) + c["gap"]
            else:
                x += c["x"]
                y += c["y"]
        elif c["kind"] == "grid":
            idx = c["index"]
            cols, rows = c["cols"], c["rows"]
            cw = (c["w"] - 2 * c["pad"] - (cols - 1) * c["gap"]) / max(1, cols)
            ch = (c["h"] - 2 * c["pad"] - (rows - 1) * c["gap"]) / max(1, rows)
            col_i, row_i = idx % cols, idx // cols
            x = c["x"] + c["pad"] + col_i * (cw + c["gap"])
            y = c["y"] + c["pad"] + row_i * (ch + c["gap"])
            if len(nums) >= 4 and nums[2] <= 0:
                nums[2] = int(cw)
            if len(nums) >= 4 and nums[3] <= 0:
                nums[3] = int(ch)
            c["index"] += 1
        else:
            x += c["x"]
            y += c["y"]
        nums[0], nums[1] = int(x), int(y)
        items.append((kind, nums, text, col, props))

    for no, raw in enumerate(open(path, encoding="utf-8"), 1):
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        try:
            t = shlex.split(s, posix=True)
        except ValueError as e:
            raise SystemExit("%s:%d: 引号解析失败：%s" % (path, no, e))
        cmd = t[0]

        if cmd == "window":
            title = t[1] if len(t) > 1 else title
            w, h = _int(t, 2, w), _int(t, 3, h)
            continue
        if cmd == "bg":
            bg = color(t[1] if len(t) > 1 else "", bg)
            continue
        if cmd in CONTAINER_CMDS:
            if cmd == "grid":
                if len(t) < 7:
                    raise SystemExit("%s:%d: grid 需要 X Y W H cols rows" % (path, no))
                c = {"kind": cmd, "x": _int(t, 1), "y": _int(t, 2), "w": _int(t, 3), "h": _int(t, 4),
                     "cols": _int(t, 5, 2), "rows": _int(t, 6, 2), "gap": _int(t, 7, 8), "pad": _int(t, 8, 10),
                     "index": 0, "fx": 0, "fy": 0}
            else:
                if len(t) < 5:
                    raise SystemExit("%s:%d: %s 需要 X Y W H" % (path, no, cmd))
                c = {"kind": cmd, "x": _int(t, 1), "y": _int(t, 2), "w": _int(t, 3), "h": _int(t, 4),
                     "gap": _int(t, 5, 8), "pad": _int(t, 6, 10), "cols": 1, "rows": 1,
                     "index": 0, "fx": 0, "fy": 0}
            stack.append(c)
            continue
        if cmd == "end":
            if not stack:
                raise SystemExit("%s:%d: 多余的 end" % (path, no))
            stack.pop()
            continue
        if cmd in LAYOUT_PROPS:
            if stack:
                stack[-1][cmd] = t[1] if len(t) > 1 else True
            else:
                meta[cmd] = t[1] if len(t) > 1 else True
            continue

        item = parse_widget(cmd, t)
        if item is None:
            raise SystemExit("%s:%d: 不认识的写法：%s" % (path, no, s))
        add_item(item)

    if stack:
        raise SystemExit("%s: 有容器没有 end" % path)
    return w, h, title, bg, items, meta


def emit(path):
    w, h, title, bg, items, meta = parse(path)
    buttons = [it for it in items if it[0] == "button"]
    lists = [it for it in items if it[0] == "list"]
    btn_arr = ",".join("{ %d,%d,%d,%d,%s }" % (n[0], n[1], n[2], n[3], q(t)) for _, n, t, _, _ in buttons) or "{0,0,0,0,0}"
    ldefs, ldraw, lhit = [], [], []
    for i, (_, n, t, _, _) in enumerate(lists):
        parts = [p for p in t.split("|") if p]
        ldefs.append("static const char *L%d[] = {%s};" % (i, ",".join(q(p) for p in parts)))
        ldefs.append("static const int LN%d = %d;" % (i, len(parts)))
        ldraw.append("""    roundrect(%d, %d, %d, 8 + LN%d * 26, 9, BORDER);
    roundrect(%d+1, %d+1, %d-2, 6 + LN%d * 26, 8, LISTC);
    for (int i = 0; i < LN%d; i++) {
        int yy = %d + 4 + i * 26;
        if (sel_list == %d && sel_row == i) { fill(%d+6, yy, %d-12, 24, LISTON); }
        ast_sys4(AST_WIN_TEXT_RGB, %d+14, yy + 5, (long)L%d[i], 0xffdbe7f5);
    }""" % (n[0], n[1], n[2], i, n[0], n[1], n[2], i, i, n[1], i, n[0], n[2], n[0], i))
        lhit.append("""    if (x >= %d && x < %d+%d && y >= %d && y < %d+8+LN%d*26) {
        int r = (y - %d - 4) / 26; if (r >= 0) { *row = r; return %d; }
    }""" % (n[0], n[0], n[2], n[1], n[1], i, n[1], i))

    draw = []
    for kind, n, txt, c, props in items:
        if kind == "footer":
            draw.append("    footer_y = %d;" % n[0])
            continue
        x, y = n[0], n[1]
        if kind == "card":
            draw.append("    card(%d,%d,%d,%d);" % tuple(n))
        elif kind in ("title", "text", "label"):
            default = T["title"] if kind == "title" else T["text"]
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xff%s);" % (x, y, q(txt), color(c, default)[1:]))
        elif kind == "button":
            draw.append("    button(%d,%d,%d,%d,%s,0);" % (x, y, n[2], n[3], q(txt)))
        elif kind == "divider":
            draw.append("    fill(%d,%d,%d,1,0xff%s);" % (x, y, n[2], color(c, T["border"])[1:]))
        elif kind == "rect":
            radius = int(props.get("radius", 0) or 0)
            if radius > 0:
                draw.append("    roundrect(%d,%d,%d,%d,%d,0xff%s);" % (x, y, n[2], n[3], radius, color(c, T["card"])[1:]))
            else:
                draw.append("    fill(%d,%d,%d,%d,0xff%s);" % (x, y, n[2], n[3], color(c, T["card"])[1:]))
        elif kind == "input":
            draw.append("    card(%d,%d,%d,%d);" % (x, y, n[2], n[3]))
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xff8fa6bd);" % (x + 12, y + 10, q(txt)))
        elif kind == "checkbox":
            checked = 1 if props.get("checked") else 0
            draw.append("    roundrect(%d,%d,18,18,3,%s);" % (x, y, "0xff" + (T["accent"] if checked else T["border"])[1:]))
            if checked:
                draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)\"x\", 0xffffffff);" % (x + 4, y + 2))
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffdbe7f5);" % (x + 26, y + 2, q(txt)))
        elif kind == "switch":
            on = 1 if props.get("checked") else 0
            draw.append("    roundrect(%d,%d,%d,%d,%d,%s);" % (x, y, n[2], n[3], n[3] // 2, "0xff" + (T["accent"] if on else T["border"])[1:]))
            kx = x + n[2] - n[3] + 2 if on else x + 2
            draw.append("    roundrect(%d,%d,%d,%d,%d,0xffffffff);" % (kx, y + 2, n[3] - 4, n[3] - 4, (n[3] - 4) // 2))
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffdbe7f5);" % (x + n[2] + 8, y + 2, q(txt)))
        elif kind == "slider":
            value = int(props.get("value", 0))
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffdbe7f5);" % (x, y, q(txt)))
            draw.append("    fill(%d,%d,%d,6,0xff%s);" % (x, y + 20, n[2], T["border"][1:]))
            draw.append("    fill(%d,%d,%d,6,0xff%s);" % (x, y + 20, int(n[2] * value / 100), T["accent"][1:]))
            draw.append("    roundrect(%d,%d,12,14,3,0xffffffff);" % (x + int(n[2] * value / 100) - 6, y + 16))
        elif kind == "progress":
            value = int(props.get("value", 0))
            draw.append("    fill(%d,%d,%d,%d,0xff%s);" % (x, y, n[2], n[3], T["border"][1:]))
            draw.append("    fill(%d,%d,%d,%d,0xff%s);" % (x, y, int(n[2] * value / 100), n[3], T["accent"][1:]))
        elif kind == "tabs":
            parts = [p for p in txt.split("|") if p]
            tw = max(1, n[2] // max(1, len(parts)))
            active = int(props.get("active", 0))
            for i, label in enumerate(parts):
                draw.append("    roundrect(%d,%d,%d,28,6,%s);" % (x + i * tw, y, tw - 4, "0xff" + (T["accent"] if i == active else T["card"])[1:]))
                draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffffffff);" % (x + i * tw + 10, y + 8, q(label)))
        elif kind == "table":
            headers = [p for p in txt.split("|") if p]
            rows = [[c for c in r.split("|")] for r in str(props.get("rows", "")).split(";") if r]
            cw = max(1, n[2] // max(1, len(headers)))
            draw.append("    fill(%d,%d,%d,24,0xff%s);" % (x, y, n[2], T["card"][1:]))
            for i, htext in enumerate(headers):
                draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffe8f0fa);" % (x + i * cw + 6, y + 7, q(htext)))
            for r, row in enumerate(rows):
                ry = y + 24 + r * 24
                draw.append("    fill(%d,%d,%d,24,0xff%s);" % (x, ry, n[2], T["list"] if r % 2 == 0 else T["card"]))
                for i, cell in enumerate(row[:len(headers)]):
                    draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xff9fb0c4);" % (x + i * cw + 6, ry + 7, q(cell)))
        elif kind in ("icon", "image"):
            draw.append("    roundrect(%d,%d,%d,%d,10,0xff%s);" % (x, y, n[2], n[3], T["accent2"][1:]))
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xffffffff);" % (x + 10, y + 10, q((txt or kind)[:1])))
        elif kind == "spacer":
            pass
    draw += ["    " + line.strip() for line in ldraw]
    hit_btn = "".join("    if (x>=%d&&x<%d+%d&&y>=%d&&y<%d+%d) return %d;\n"
                      % (n[0], n[0], n[2], n[1], n[1], n[3], i)
                      for i, (_, n, _, _, _) in enumerate(buttons))
    hit_list = "\n".join(lhit)
    drawtxt = "\n".join(draw)
    defs = "\n".join(ldefs)

    return f'''/* tools/xui.py 从 {path} 生成，别手改 */
#include <aster/sys.h>
#define AST_WIN_CREATE 1070
#define AST_WIN_MAP 1071
#define AST_WIN_PRESENT 1072
#define AST_WIN_POLL 1073
#define AST_WIN_CLOSE 1074
#define AST_WIN_TEXT_RGB 1077

#define BG 0xff{bg[1:]}
#define CARD 0xff{T['card'][1:]}
#define BORDER 0xff{T['border'][1:]}
#define ACCENT 0xff{T['accent'][1:]}
#define ACCENT2 0xff{T['accent2'][1:]}
#define LISTC 0xff{T['list'][1:]}
#define LISTON 0xff{T['list_on'][1:]}
#define FOOTC 0xff{T['foot'][1:]}
#define W {w}
#define H {h}
#define AW 10

{defs}
static unsigned *fb;
static int footer_y = H - 34;
static int sel_list = -1, sel_row = -1;
static char status[96];
static const char *BTN_LBL[1] = {{0}};
static const char *btn_label(int i) {{
    static const char *t[] = {{ {",".join(q(t) for _,_,t,_,_ in buttons) or "0"} }};
    return t[i];
}}

static void fill(int x, int y, int w, int h, unsigned c) {{
    if (x < 0) {{ w += x; x = 0; }}
    if (y < 0) {{ h += y; y = 0; }}
    if (x + w > W) w = W - x;
    if (y + h > H) h = H - y;
    for (int j = 0; j < h; j++) for (int i = 0; i < w; i++) fb[(y+j)*W + x+i] = c;
}}
static void roundrect(int x, int y, int w, int h, int r, unsigned c) {{
    fill(x+r, y, w-2*r, h, c); fill(x, y+r, w, h-2*r, c);
    for (int j = 0; j < r; j++) {{
        int dx = r - j, span = 0;
        while (span*span + dx*dx <= r*r) span++;
        fill(x+r-span, y+j, w-2*(r-span), 1, c);
        fill(x+r-span, y+h-1-j, w-2*(r-span), 1, c);
    }}
}}
static void card(int x, int y, int w, int h) {{
    roundrect(x,y,w,h,10,BORDER); roundrect(x+1,y+1,w-2,h-2,9,CARD);
}}
static void button(int x, int y, int w, int h, const char *s, int on) {{
    roundrect(x,y,w,h,7,on?ACCENT2:ACCENT);
    int tw = 0; for (const char *p = s; *p; p++) tw += AW;
    ast_sys4(AST_WIN_TEXT_RGB, x+(w-tw)/2, y+(h-14)/2, (long)s, 0xffffffff);
}}
static void draw_all(void) {{
    fill(0,0,W,H,BG);
{drawtxt}
    if (status[0]) ast_sys4(AST_WIN_TEXT_RGB, 24, footer_y, (long)status, FOOTC);
    ast_sys3(AST_WIN_PRESENT, 0, 0, 0);
}}
static int hit_button(int x, int y) {{
{hit_btn}    return -1;
}}
static int hit_list(int x, int y, int *row) {{
{hit_list}
    return -1;
}}
static void set_status(const char *tag, const char *s) {{
    int n = 0; while (tag[n] && n < 20) {{ status[n] = tag[n]; n++; }}
    status[n++]=':'; status[n++]=' ';
    int i = 0; while (s && s[i] && n < 92) status[n++] = s[i++];
    status[n]=0;
}}
int main(void) {{
    if (ast_sys3(AST_WIN_CREATE, (long){q(title)}, W, H) < 0) return 1;
    long addr = ast_sys3(AST_WIN_MAP, 0, 0, 0);
    if (addr <= 0) return 2;
    fb = (unsigned *)addr;
    draw_all();
    int ev[4];
    for (;;) {{
        long r = ast_sys3(AST_WIN_POLL, (long)ev, 0, 0);
        if (r == 3) break;
        if (r == 1 && ev[0] == 1 && ev[1] == 0x1b) break;
        if (r == 2) {{
            int x = ev[1], y = ev[2];
            int bi = hit_button(x, y);
            if (bi >= 0) {{ set_status("点击", btn_label(bi)); draw_all(); continue; }}
            int row = 0, li = hit_list(x, y, &row);
            if (li >= 0) {{
                int n = 0;
{chr(10).join(f"                if (li == {i}) n = LN{i};" for i in range(len(lists))) if lists else "                (void)0;"}
                if (row < n) {{ sel_list = li; sel_row = row; set_status("选中", ""); draw_all(); }}
            }}
        }}
    }}
    ast_sys1(AST_WIN_CLOSE, 0);
    return 0;
}}
'''


def main(argv=None):
    ap = argparse.ArgumentParser(description="星芒 UI 编译器（.xui → .c）")
    ap.add_argument("src", nargs="?", default=None)
    ap.add_argument("-o", "--out", default=None)
    ap.add_argument("--check", action="store_true", help="只解析不生成 C")
    ap.add_argument("--lexicon", action="store_true", help="输出 UI 词法统计")
    ap.add_argument("--version", action="store_true", help="显示版本")
    args = ap.parse_args(argv)
    if args.version:
        print("xui 1.0.6")
        return 0
    if args.lexicon:
        ui = by_family().get("ui", []) if by_family else []
        print(f"XUI Lexicon: {len(ui)} UI tokens; total Xing lexicon {LEXICON_COUNT}")
        return 0
    if not args.src:
        ap.error("缺少 .xui 源文件")
    if args.check:
        w, h, title, bg, items, meta = parse(args.src)
        print(f"✓ {args.src} 解析通过：{w}x{h}，{len(items)} 个控件，{len(meta)} 个布局属性")
        return 0
    out = args.out or args.src.rsplit(".", 1)[0] + ".c"
    open(out, "w", encoding="utf-8").write(emit(args.src))
    print("xui: %s → %s" % (args.src, out))
    return 0


if __name__ == "__main__":
    sys.exit(main())

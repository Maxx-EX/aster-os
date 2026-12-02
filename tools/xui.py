#!/usr/bin/env python3
"""xui.py —— Aster 自创 UI 语言（.xui）编译器

  python3 tools/xui.py demo.xui -o build/demo.c
  ../aster-pkg/toolchains/build.sh c build/demo.c demo

语法（一行一条，以 # 开头是注释）：
  window "标题" 640 420
  bg #0f141b
  card   X Y W H
  title  X Y "文字"
  text   X Y "文字" #9fb3c8
  button X Y W H "文字"
  list   X Y W "甲|乙|丙"
  footer Y
"""
import re, sys

T = dict(bg="#0e131a", card="#161d27", border="#26313f", title="#e8f0fa",
         text="#9fb0c4", accent="#2f6fed", accent2="#2452b8",
         list="#1d2633", list_on="#27364a", foot="#6f8299")


def color(v, d):
    if not v:
        return d
    if not re.fullmatch(r"#[0-9a-fA-F]{3}([0-9a-fA-F]{3})?", v):
        raise SystemExit("颜色写法不对：%s" % v)
    if len(v) == 4:
        v = "#" + "".join(c * 2 for c in v[1:])
    return v


def q(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def parse(path):
    w, h, title, bg = 640, 420, "Aster UI", T["bg"]
    items = []
    for no, raw in enumerate(open(path, encoding="utf-8"), 1):
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        m = re.fullmatch(r'window\s+"([^"]*)"\s+(\d+)\s+(\d+)', s)
        if m:
            title, w, h = m.group(1), int(m.group(2)), int(m.group(3))
            continue
        m = re.fullmatch(r"bg\s+(#[0-9a-fA-F]{3,6})", s)
        if m:
            bg = color(m.group(1), bg)
            continue
        m = re.fullmatch(r"card\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)", s)
        if m:
            items.append(("card", [int(x) for x in m.groups()], None, None))
            continue
        m = re.fullmatch(r"footer\s+(\d+)", s)
        if m:
            items.append(("footer", [int(m.group(1))], None, None))
            continue
        m = re.fullmatch(r'(title|text)\s+(\d+)\s+(\d+)\s+"([^"]*)"(?:\s+(#[0-9a-fA-F]{3,6}))?', s)
        if m:
            items.append((m.group(1), [int(m.group(2)), int(m.group(3))], m.group(4), m.group(5)))
            continue
        m = re.fullmatch(r'button\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+"([^"]*)"', s)
        if m:
            items.append(("button", [int(m.group(i)) for i in range(1, 5)], m.group(5), None))
            continue
        m = re.fullmatch(r'list\s+(\d+)\s+(\d+)\s+(\d+)\s+"([^"]*)"', s)
        if m:
            items.append(("list", [int(m.group(1)), int(m.group(2)), int(m.group(3))], m.group(4), None))
            continue
        raise SystemExit("%s:%d: 不认识的写法：%s" % (path, no, s))
    return w, h, title, bg, items


def emit(path):
    w, h, title, bg, items = parse(path)
    buttons = [it for it in items if it[0] == "button"]
    lists = [it for it in items if it[0] == "list"]
    btn_arr = ",".join("{ %d,%d,%d,%d,%s }" % (n[0], n[1], n[2], n[3], q(t)) for _, n, t, _ in buttons) or "{0,0,0,0,0}"
    ldefs, ldraw, lhit = [], [], []
    for i, (_, n, t, _) in enumerate(lists):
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
    for kind, n, txt, c in items:
        if kind == "card":
            draw.append("    card(%d,%d,%d,%d);" % (n[0], n[1], n[2], n[3]))
        elif kind == "footer":
            draw.append("    footer_y = %d;" % n[0])
        elif kind == "title":
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xff%s);" % (n[0], n[1], q(txt), color(c, T["title"])[1:]))
        elif kind == "text":
            draw.append("    ast_sys4(AST_WIN_TEXT_RGB, %d, %d, (long)%s, 0xff%s);" % (n[0], n[1], q(txt), color(c, T["text"])[1:]))
        elif kind == "button":
            draw.append("    button(%d,%d,%d,%d,%s,0);" % (n[0], n[1], n[2], n[3], q(txt)))
    draw += ["    " + line.strip() for line in ldraw]
    hit_btn = "".join("    if (x>=%d&&x<%d+%d&&y>=%d&&y<%d+%d) return %d;\n"
                      % (n[0], n[0], n[2], n[1], n[1], n[3], i)
                      for i, (_, n, _, _) in enumerate(buttons))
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
    static const char *t[] = {{ {",".join(q(t) for _,_,t,_ in buttons) or "0"} }};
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
{chr(10).join(f"                if (li == {i}) n = LN{i};" for i in range(len(lists)) or [0])}
                if (row < n) {{ sel_list = li; sel_row = row; set_status("选中", ""); draw_all(); }}
            }}
        }}
    }}
    ast_sys1(AST_WIN_CLOSE, 0);
    return 0;
}}
'''


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__); sys.exit(1)
    out = sys.argv[3] if len(sys.argv) > 3 and sys.argv[2] == "-o" else sys.argv[1].rsplit(".",1)[0] + ".c"
    open(out, "w", encoding="utf-8").write(emit(sys.argv[1]))
    print("xui: %s → %s" % (sys.argv[1], out))

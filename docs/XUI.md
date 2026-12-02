# 星芒 UI 语言（.xui）

和星语一起发布的声明式界面语言：一行一个控件，编译成 C，再走 `aster-pkg` 同一套
`build.sh` 出 `.asp`。它不是另一套运行时，窗口、字体、事件全部还是 Aster 的
1070–1077 系统调用。

```xui
window "Aster UI · 声明式" 560 380
bg #0b1016
card 24 24 512 150
title 48 52 "自创 UI 语言"
text 48 86 "一行一条声明，编译成 .asp" #8fa6bd
list 48 190 240 "声明式|可点击|同包星语"
button 320 190 120 34 "加一"
footer 340
```

编译：

```sh
python3 tools/xui.py examples/demo.xui -o build/demo.c
../aster-pkg/toolchains/build.sh c build/demo.c demo
```

控件：

| 写法 | 说明 |
|---|---|
| `window "标题" W H` | 窗口标题与内容区尺寸，上限 720×480 |
| `bg #RRGGBB` | 背景色 |
| `card X Y W H` | 圆角卡片，带 1px 描边 |
| `title X Y "文字"` | 标题字色 |
| `text X Y "文字" [#色]` | 正文 |
| `button X Y W H "文字"` | 蓝色按钮，点击在底部回执 |
| `list X Y W "甲\|乙\|丙"` | 可点选列表 |
| `footer Y` | 状态行纵坐标 |

按钮与列表的命中区在编译期就算好，不用运行时查表；Esc 或标题栏圆点关窗。

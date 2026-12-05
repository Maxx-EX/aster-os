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

## v1.0.6 布局词法扩展

`tools/xui.py` 现在支持 233 个 UI 词法符号，并新增以下可编译控件/容器：

| 写法 | 说明 |
|---|---|
| `label X Y "文字"` | 文本标签，等价于 `text` |
| `divider X Y W [#色]` | 1px 分割线 |
| `rect X Y W H [#色] [圆角]` | 矩形或圆角矩形 |
| `input X Y W H "占位文字"` | 输入框外观 |
| `checkbox X Y W H "标签" [checked]` | 复选框外观 |
| `switch X Y W H "标签" [on]` | 开关外观 |
| `slider X Y W H "标签" 0..100` | 滑杆外观 |
| `progress X Y W H 0..100` | 进度条 |
| `tabs X Y W H "A\|B\|C" 激活项` | 选项卡 |
| `table X Y W H "表头1\|表头2" "行1格1\|行1格2;行2..."` | 静态表格 |
| `icon X Y W H "名称"` / `image X Y W H "名称"` | 图标/图片占位 |
| `hbox X Y W H [gap] [padding]` ... `end` | 水平流式容器 |
| `vbox X Y W H [gap] [padding]` ... `end` | 垂直流式容器 |
| `grid X Y W H cols rows [gap] [padding]` ... `end` | 网格容器 |
| `spacer X Y W H` | 布局空白占位 |
| `gap` / `padding` / `align` / `flex` / `weight` / `radius` / `border` | 布局属性词法 |

容器内子控件使用相对坐标；当子控件前两个坐标为 `0 0` 时，`hbox/vbox/grid` 会按容器方向自动排列。显式相对坐标会叠加到容器原点。

```xui
window "星芒布局" 720 480
bg #0b1016
hbox 24 22 672 54 12 10
  button 0 0 112 34 "运行"
  button 0 0 112 34 "检查"
  switch 0 0 44 24 "暗色" checked
end
vbox 24 92 330 304 10 12
  title 0 0 "布局控件"
  checkbox 0 0 18 18 "自动保存" checked
  slider 0 0 270 34 "音量" 62
  progress 0 0 270 14 48
end
grid 378 92 318 304 2 3 10 12
  card 0 0 0 0
  card 0 0 0 0
end
tabs 24 414 672 34 "语法|UI|平台|文档" 0
```

编译与检查：

```sh
python3 tools/xui.py examples/layout.xui --check
python3 tools/xui.py examples/layout.xui -o build/layout.c
python3 tools/xui.py --lexicon
```

当前扩展控件主要在编译期生成静态绘制代码；按钮和列表仍保留点击命中与状态回执。复选框、开关、滑杆、表格等交互状态机将在后续版本接入 Aster 窗口事件循环。

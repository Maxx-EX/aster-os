#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""星语 / 星芒 UI 词法目录（Xing Lexicon）。

这里集中维护编辑器高亮、`xing lexicon`、文档生成和 XUI 词法校验使用的符号目录。
support 字段含义：
- native: 当前星语编译器/解释器或 XUI 编译器已经实现；
- highlight: 词法、编辑器和文档已识别，语法/运行时仍在扩展；
- planned: 已进入路线图的平台或标准库符号。

注意：词法目录数量不等于已实现运行时数量。发布说明会同时列出“已实现”和“词法预览”。
"""

from __future__ import annotations

VERSION = "1.0.6"
LEXICON_VERSION = VERSION

FAMILIES = {
    "core": "星语核心语法",
    "type": "类型与字面量",
    "operator": "运算符与分隔符",
    "builtin": "解释器内建函数",
    "stdlib": "标准库与系统接口",
    "ui": "星芒 UI 布局词法",
    "platform": "平台与工具链",
    "editor": "编辑器与元语法",
}

_ENTRIES: list[dict[str, str]] = []
_SEEN: set[str] = set()


def add(lexeme: str, family: str, kind: str, description: str, support: str = "highlight") -> None:
    lexeme = lexeme.strip()
    if not lexeme or lexeme in _SEEN:
        return
    _SEEN.add(lexeme)
    _ENTRIES.append({
        "lexeme": lexeme,
        "family": family,
        "kind": kind,
        "description": description,
        "support": support,
    })


def add_many(items, family: str, kind: str, support: str = "highlight") -> None:
    for item in items:
        if isinstance(item, tuple):
            lexeme, description = item[0], item[1]
            item_support = item[2] if len(item) > 2 else support
        else:
            lexeme, description, item_support = item, item, support
        add(lexeme, family, kind, description, item_support)


# 1) 核心语法：当前 xingc/xingrun 已实现的标为 native。
CORE_NATIVE = [
    ("let", "声明局部变量或定长数组"), ("fn", "声明函数"), ("return", "从函数返回"),
    ("if", "条件分支"), ("else", "条件否则分支"), ("while", "前置条件循环"),
    ("for", "C 风格三段循环"), ("print", "输出字符串和整数"), ("break", "跳出循环"),
    ("continue", "进入下一轮循环"), ("true", "布尔真"), ("false", "布尔假"),
    ("do", "do-while 循环"), ("loop", "无限循环"),
]
CORE_EXTENDED = [
    ("elif", "else if 的简写"), ("switch", "多分支选择"), ("case", "switch 分支"),
    ("default", "switch 默认分支"), ("match", "模式匹配"), ("when", "匹配条件"),
    ("struct", "结构体声明"), ("enum", "枚举声明"), ("union", "联合体声明"),
    ("interface", "接口声明"), ("impl", "实现块"), ("trait", "行为契约"),
    ("class", "类声明"), ("new", "构造对象"), ("self", "当前对象"), ("this", "当前对象别名"),
    ("import", "导入模块"), ("export", "导出符号"), ("module", "模块声明"),
    ("package", "包声明"), ("include", "包含源码"), ("use", "引入命名空间"),
    ("namespace", "命名空间"), ("const", "编译期常量"), ("static", "静态存储"),
    ("mut", "可变绑定"), ("var", "可变变量别名"), ("val", "只读绑定"),
    ("type", "类型别名"), ("alias", "别名声明"), ("generic", "泛型声明"),
    ("where", "泛型约束"), ("async", "异步函数"), ("await", "等待异步结果"),
    ("yield", "生成器产出"), ("spawn", "启动任务"), ("select", "多路等待"),
    ("try", "异常捕获块"), ("catch", "捕获异常"), ("finally", "清理块"),
    ("throw", "抛出异常"), ("raise", "抛出异常别名"), ("assert", "断言"),
    ("defer", "延迟执行"), ("go", "并发启动"), ("chan", "通道类型"),
    ("map", "键值映射"), ("set", "集合"), ("tuple", "元组"), ("record", "记录类型"),
    ("range", "区间表达式"), ("in", "成员判断"), ("not", "逻辑非关键字"),
    ("and", "逻辑与关键字"), ("or", "逻辑或关键字"), ("is", "类型判断"),
    ("as", "类型转换"), ("sizeof", "类型大小"), ("typeof", "运行时类型"),
    ("unsafe", "不安全块"), ("extern", "外部函数"), ("inline", "内联提示"),
    ("pub", "公开可见性"), ("priv", "私有可见性"), ("protected", "受保护可见性"),
    ("readonly", "只读字段"), ("optional", "可空类型"), ("null", "空值"),
    ("none", "无值"), ("some", "可选值"), ("with", "资源上下文"),
    ("using", "资源释放上下文"), ("lock", "临界区"), ("atomic", "原子操作"),
]
add_many(CORE_NATIVE, "core", "keyword", "native")
add_many(CORE_EXTENDED, "core", "keyword", "highlight")

# 2) 类型与字面量。
TYPES = [
    ("i8", "8 位有符号整数"), ("u8", "8 位无符号整数"), ("i16", "16 位有符号整数"),
    ("u16", "16 位无符号整数"), ("i32", "32 位有符号整数"), ("u32", "32 位无符号整数"),
    ("i64", "64 位有符号整数"), ("u64", "64 位无符号整数"), ("isize", "指针宽度有符号整数"),
    ("usize", "指针宽度无符号整数"), ("f32", "32 位浮点"), ("f64", "64 位浮点"),
    ("bool", "布尔类型"), ("char", "单字符"), ("str", "字符串"), ("string", "可变字符串"),
    ("bytes", "字节数组"), ("array", "定长数组"), ("slice", "数组切片"), ("vec", "动态数组"),
    ("list", "列表"), ("dict", "字典"), ("hashmap", "哈希表"), ("option", "可选值"),
    ("result", "成功/失败结果"), ("error", "错误类型"), ("pointer", "裸指针"),
    ("ref", "引用"), ("mutref", "可变引用"), ("void", "无返回值"), ("nil", "空值"),
    ("int", "整数别名"), ("float", "浮点别名"), ("double", "双精度浮点"),
    ("decimal", "十进制高精度数"), ("bigint", "任意精度整数"), ("rune", "Unicode 码位"),
    ("json", "JSON 值"), ("xml", "XML 节点"), ("regex", "正则表达式"),
    ("datetime", "日期时间"), ("duration", "时间长度"), ("uuid", "UUID"),
    ("color", "颜色值"), ("rect", "矩形"), ("point", "坐标点"), ("size", "尺寸"),
]
add_many(TYPES, "type", "type", "highlight")

# 3) 运算符、分隔符和字面量符号。
OPERATORS = [
    ("+", "加法/正号"), ("-", "减法/负号"), ("*", "乘法"), ("/", "除法"), ("%", "取模"),
    ("==", "相等"), ("!=", "不等"), ("<", "小于"), ("<=", "小于等于"), (">", "大于"),
    (">=", "大于等于"), ("&&", "逻辑与"), ("||", "逻辑或"), ("!", "逻辑非"),
    ("&", "按位与"), ("|", "按位或"), ("^", "按位异或"), ("~", "按位取反"),
    ("<<", "左移"), (">>", "右移"), ("=", "赋值"), ("+=", "加赋值"), ("-=", "减赋值"),
    ("*=", "乘赋值"), ("/=", "除赋值"), ("%=", "取模赋值"), ("&=", "与赋值"),
    ("|=", "或赋值"), ("^=", "异或赋值"), ("<<=", "左移赋值"), (">>=", "右移赋值"),
    ("?", "三元条件"), (":", "三元分支/标签"), ("(", "左括号"), (")", "右括号"),
    ("[", "左方括号"), ("]", "右方括号"), ("{", "左花括号"), ("}", "右花括号"),
    (",", "参数/元素分隔"), (";", "语句结束"), (".", "成员访问"), ("->", "函数返回/箭头"),
    ("=>", "Lambda 箭头"), ("::", "命名空间路径"), ("..", "区间起点"), ("..=", "闭区间"),
    ("...", "可变参数"), ("@", "装饰器/属性"), ("#", "注释/预处理"), ("$", "变量/宏前缀"),
    ("\\", "续行/转义"), ("`", "模板字符串"), ("'", "字符字面量"), ('"', "字符串字面量"),
    ("++", "自增"), ("--", "自减"), ("**", "幂运算"), ("//", "整除/注释"),
    ("==", "相等比较"), ("!=", "不等比较"), ("<=>", "三路比较"), ("??", "空值合并"),
    ("?.", "可选链"), ("&?", "安全引用"), ("<-", "通道接收"), ("<-", "通道发送"),
    ("|>", "管道"), ("~=", "近似相等"), ("=~", "正则匹配"), ("<->", "双向绑定"),
]
add_many(OPERATORS, "operator", "operator", "native")

# 4) 解释器内建函数：xingrun.py 实际实现。
BUILTINS = [
    ("print", "输出参数"), ("println", "输出并换行"), ("len", "长度"), ("abs", "绝对值"),
    ("min", "最小值"), ("max", "最大值"), ("sum", "求和"), ("avg", "平均值"),
    ("int", "转整数"), ("str", "转字符串"), ("bool", "转布尔"), ("float", "转浮点"),
    ("range", "生成整数区间"), ("enumerate", "带索引遍历"), ("zip", "并行遍历"),
    ("sort", "排序"), ("reverse", "反转"), ("append", "追加元素"), ("pop", "弹出元素"),
    ("contains", "包含判断"), ("join", "拼接字符串"), ("split", "分割字符串"),
    ("trim", "去除空白"), ("upper", "转大写"), ("lower", "转小写"), ("replace", "替换子串"),
    ("starts_with", "前缀判断"), ("ends_with", "后缀判断"), ("find", "查找位置"),
    ("substr", "截取子串"), ("format", "格式化字符串"), ("input", "读取一行输入"),
    ("exit", "退出解释器"), ("sleep", "休眠毫秒"), ("now", "当前时间戳"),
    ("sqrt", "平方根"), ("pow", "幂"), ("floor", "向下取整"), ("ceil", "向上取整"),
    ("round", "四舍五入"), ("clamp", "区间限制"), ("random", "随机数"),
    ("seed", "随机种子"), ("type_of", "运行时类型名"), ("is_none", "空值判断"),
    ("to_hex", "转十六进制"), ("from_hex", "十六进制转整数"), ("bytes", "转字节"),
    ("list", "转列表"), ("dict", "转字典"), ("set", "转集合"), ("tuple", "转元组"),
    ("keys", "字典键"), ("values", "字典值"), ("items", "字典键值对"),
    ("get", "安全取值"), ("set", "设置键值"), ("delete", "删除元素"),
    ("copy", "浅拷贝"), ("deep_copy", "深拷贝"), ("equal", "深度相等"),
    ("assert_eq", "断言相等"), ("assert_true", "断言为真"), ("panic", "抛出运行时错误"),
    ("todo", "未实现标记"), ("debug", "调试输出"), ("trace", "跟踪输出"),
    ("log_info", "信息日志"), ("log_warn", "警告日志"), ("log_error", "错误日志"),
    ("open", "打开文件"), ("read_file", "读取文件"), ("write_file", "写入文件"),
    ("append_file", "追加文件"), ("exists", "路径存在"), ("is_file", "是否文件"),
    ("is_dir", "是否目录"), ("mkdir", "创建目录"), ("remove", "删除路径"),
    ("rename", "重命名"), ("copy_file", "复制文件"), ("list_dir", "列目录"),
    ("cwd", "当前工作目录"), ("chdir", "切换目录"), ("env", "读取环境变量"),
    ("args", "命令行参数"), ("platform", "运行平台"), ("arch", "CPU 架构"),
    ("exec", "执行外部命令"), ("shell", "Shell 执行"), ("run", "运行子进程"),
    ("parse_json", "解析 JSON"), ("dump_json", "序列化 JSON"), ("parse_xml", "解析 XML"),
    ("url_encode", "URL 编码"), ("url_decode", "URL 解码"), ("base64_encode", "Base64 编码"),
    ("base64_decode", "Base64 解码"), ("sha256", "SHA-256 摘要"), ("md5", "MD5 摘要"),
    ("hash", "通用哈希"), ("uuid", "生成 UUID"), ("color_rgb", "RGB 颜色"),
    ("color_hex", "十六进制颜色"), ("rect", "构造矩形"), ("point", "构造坐标"),
]
add_many(BUILTINS, "builtin", "builtin", "native")

# 5) 标准库 / Aster 系统接口词法。
STDLIB = [
    ("std.io", "标准输入输出"), ("std.fs", "文件系统"), ("std.net", "网络"),
    ("std.http", "HTTP 客户端/服务端"), ("std.tcp", "TCP 套接字"), ("std.udp", "UDP 套接字"),
    ("std.dns", "DNS 解析"), ("std.tls", "TLS 加密"), ("std.time", "时间"),
    ("std.thread", "线程"), ("std.sync", "同步原语"), ("std.channel", "通道"),
    ("std.memory", "内存管理"), ("std.alloc", "分配器"), ("std.string", "字符串"),
    ("std.array", "数组"), ("std.vec", "动态数组"), ("std.map", "映射"),
    ("std.set", "集合"), ("std.math", "数学"), ("std.random", "随机数"),
    ("std.json", "JSON"), ("std.xml", "XML"), ("std.csv", "CSV"), ("std.yaml", "YAML"),
    ("std.toml", "TOML"), ("std.regex", "正则"), ("std.path", "路径"),
    ("std.env", "环境变量"), ("std.process", "进程"), ("std.args", "命令行参数"),
    ("std.os", "操作系统"), ("std.fmt", "格式化"), ("std.log", "日志"),
    ("std.test", "测试框架"), ("std.assert", "断言"), ("std.unit", "单元测试"),
    ("std.ui", "UI 运行时"), ("std.xui", "星芒 UI"), ("std.gfx", "图形"),
    ("std.input", "输入设备"), ("std.keyboard", "键盘"), ("std.mouse", "鼠标"),
    ("std.touch", "触摸"), ("std.window", "窗口"), ("std.font", "字体"),
    ("std.image", "图像"), ("std.audio", "音频"), ("std.video", "视频"),
    ("std.syscall", "系统调用"), ("std.fs.asterfs", "AsterFS"), ("std.pkg", "包管理"),
    ("std.pkg.asp", "ASP 应用包"), ("std.pkg.ase", "ASE 占位包"), ("std.pkg.aup", "AUP 更新包"),
    ("std.pkg.asepk", "ASEPKG 包格式"), ("std.boot", "引导"), ("std.kernel", "内核接口"),
    ("std.driver", "驱动"), ("std.sdhci", "SDHCI 控制器"), ("std.sdio", "SDIO 总线"),
    ("std.wifi", "WiFi"), ("std.bluetooth", "蓝牙"), ("std.usb", "USB"),
    ("std.gpio", "GPIO"), ("std.i2c", "I2C"), ("std.spi", "SPI"), ("std.uart", "串口"),
    ("std.rtc", "实时时钟"), ("std.pwm", "PWM"), ("std.adc", "ADC"), ("std.dac", "DAC"),
    ("std.led", "LED"), ("std.sensor", "传感器"), ("std.display", "显示"),
    ("std.framebuffer", "帧缓冲"), ("std.virtio", "VirtIO"), ("std.ethernet", "以太网"),
    ("std.dhcp", "DHCP"), ("std.dns", "DNS"), ("std.socket", "套接字"),
    ("std.http.server", "HTTP 服务"), ("std.http.client", "HTTP 客户端"),
    ("std.websocket", "WebSocket"), ("std.mqtt", "MQTT"), ("std.ftp", "FTP"),
    ("std.serial", "串口通信"), ("std.termux", "Termux 适配"), ("std.qemu", "QEMU 适配"),
    ("std.rpi", "树莓派适配"), ("std.windows", "Windows 适配"), ("std.linux", "Linux 适配"),
    ("std.android", "Android 适配"), ("std.ios", "iOS 适配"), ("std.macos", "macOS 适配"),
    ("std.web", "Web 适配"), ("std.wasm", "WebAssembly"), ("std.ndk", "Android NDK"),
    ("std.sdk", "Aster SDK"), ("std.toolchain", "工具链"), ("std.cross", "交叉编译"),
    ("std.elf", "ELF 加载"), ("std.ld", "链接脚本"), ("std.crt", "C 运行时"),
    ("std.libc", "AsterLibc"), ("std.rust", "Rust 互操作"), ("std.c", "C 互操作"),
    ("std.asm", "汇编互操作"), ("std.kotlin", "Kotlin 互操作"), ("std.jni", "JNI"),
    ("std.ffi", "外部函数接口"), ("std.dlopen", "动态加载"), ("std.shared", "共享库"),
    ("std.archive", "压缩归档"), ("std.tar", "TAR"), ("std.zip", "ZIP"), ("std.xz", "XZ"),
    ("std.gzip", "GZIP"), ("std.zstd", "ZSTD"), ("std.hash", "哈希"),
    ("std.crypto", "加密"), ("std.sign", "签名"), ("std.avp", "AVP 校验"),
    ("std.update", "更新"), ("std.release", "发行"), ("std.website", "官网同步"),
]
add_many(STDLIB, "stdlib", "module", "highlight")

# 6) 星芒 UI 布局词法：xui.py 已实现的标 native。
UI_NATIVE = [
    ("window", "窗口根节点"), ("bg", "背景色"), ("card", "圆角卡片"), ("title", "标题文本"),
    ("text", "正文文本"), ("button", "按钮"), ("list", "可点选列表"), ("footer", "状态栏纵坐标"),
    ("label", "文本标签"), ("divider", "分割线"), ("rect", "矩形/圆角矩形"),
    ("input", "输入框外观"), ("checkbox", "复选框"), ("switch", "开关"), ("slider", "滑杆"),
    ("progress", "进度条"), ("tabs", "选项卡"), ("table", "表格"), ("icon", "图标占位"),
    ("image", "图片占位"), ("hbox", "水平容器"), ("vbox", "垂直容器"), ("grid", "网格容器"),
    ("end", "容器结束"), ("spacer", "弹性空白"), ("padding", "内边距"), ("gap", "子项间距"),
    ("align", "对齐方式"), ("radius", "圆角半径"), ("border", "边框"), ("shadow", "阴影"),
    ("font", "字体"), ("color", "颜色"), ("flex", "弹性比例"), ("weight", "布局权重"),
    ("wrap", "自动换行"), ("center", "居中"), ("left", "左对齐"), ("right", "右对齐"),
    ("top", "顶部对齐"), ("bottom", "底部对齐"), ("fill", "填满父容器"), ("fixed", "固定定位"),
    ("absolute", "绝对定位"), ("relative", "相对定位"), ("row", "行布局"), ("column", "列布局"),
    ("stack", "层叠布局"), ("margin", "外边距"), ("anchor", "锚点"), ("width", "宽度"),
    ("height", "高度"), ("x", "横坐标"), ("y", "纵坐标"), ("w", "宽度简写"), ("h", "高度简写"),
    ("visible", "可见性"), ("enabled", "可用状态"), ("checked", "选中状态"), ("active", "激活状态"),
    ("value", "数值"), ("placeholder", "占位文本"), ("items", "条目集合"), ("header", "表头"),
    ("row", "表格行"), ("cell", "单元格"), ("column", "表格列"), ("scroll", "滚动区域"),
    ("scrollbar", "滚动条"), ("menu", "菜单"), ("menubar", "菜单栏"), ("toolbar", "工具栏"),
    ("statusbar", "状态栏"), ("navbar", "导航栏"), ("sidebar", "侧栏"), ("dock", "停靠栏"),
    ("dialog", "对话框"), ("modal", "模态框"), ("popup", "弹出层"), ("tooltip", "提示气泡"),
    ("badge", "角标"), ("chip", "标签芯片"), ("avatar", "头像"), ("separator", "分隔符"),
    ("group", "分组"), ("panel", "面板"), ("section", "分区"), ("header", "区域头"),
    ("footer", "区域尾"), ("canvas", "画布"), ("shape", "形状"), ("line", "直线"),
    ("circle", "圆形"), ("ellipse", "椭圆"), ("polygon", "多边形"), ("path", "矢量路径"),
    ("gradient", "渐变"), ("opacity", "透明度"), ("blur", "模糊"), ("transform", "变换"),
    ("rotate", "旋转"), ("scale", "缩放"), ("translate", "平移"), ("animation", "动画"),
    ("duration", "动画时长"), ("easing", "缓动函数"), ("transition", "过渡"), ("keyframe", "关键帧"),
    ("layout", "布局模式"), ("flow", "流式布局"), ("grid", "网格布局"), ("flexbox", "弹性盒"),
    ("constraint", "约束布局"), ("anchor", "锚定约束"), ("spacing", "间距"), ("density", "密度"),
    ("responsive", "响应式"), ("breakpoint", "断点"), ("theme", "主题"), ("dark", "深色主题"),
    ("light", "浅色主题"), ("accent", "强调色"), ("primary", "主色"), ("secondary", "辅助色"),
    ("success", "成功色"), ("warning", "警告色"), ("danger", "危险色"), ("info", "信息色"),
    ("surface", "表面色"), ("outline", "描边色"), ("text_primary", "主文本色"),
    ("text_secondary", "次文本色"), ("text_disabled", "禁用文本色"), ("border_color", "边框色"),
    ("background", "背景属性"), ("foreground", "前景属性"), ("font_size", "字号"),
    ("font_weight", "字重"), ("font_family", "字体族"), ("line_height", "行高"),
    ("letter_spacing", "字间距"), ("text_align", "文本对齐"), ("text_wrap", "文本换行"),
    ("overflow", "溢出处理"), ("clip", "裁剪"), ("ellipsis", "省略号"), ("cursor", "鼠标指针"),
    ("hover", "悬停状态"), ("pressed", "按下状态"), ("focus", "焦点状态"), ("disabled", "禁用状态"),
    ("selected", "选中状态"), ("expanded", "展开状态"), ("collapsed", "折叠状态"),
    ("tab_index", "焦点顺序"), ("shortcut", "快捷键"), ("access_key", "访问键"),
    ("event", "事件"), ("on_click", "点击事件"), ("on_change", "变化事件"), ("on_input", "输入事件"),
    ("on_submit", "提交事件"), ("on_key", "键盘事件"), ("on_pointer", "指针事件"),
    ("on_scroll", "滚动事件"), ("on_resize", "尺寸变化"), ("on_load", "加载事件"),
    ("bind", "数据绑定"), ("model", "数据模型"), ("state", "状态"), ("store", "状态仓库"),
    ("component", "组件"), ("template", "模板"), ("slot", "插槽"), ("props", "属性"),
    ("emit", "发送事件"), ("watch", "监听变化"), ("computed", "计算属性"), ("reactive", "响应式"),
    ("virtual_list", "虚拟列表"), ("lazy_load", "懒加载"), ("pagination", "分页"),
    ("search", "搜索框"), ("filter", "过滤器"), ("sort", "排序"), ("drag", "拖拽"),
    ("drop", "放置"), ("resize", "调整大小"), ("move", "移动"), ("pinch", "捏合手势"),
    ("swipe", "滑动手势"), ("long_press", "长按"), ("double_click", "双击"),
]
add_many(UI_NATIVE, "ui", "ui-token", "native")

# 7) 平台、工具链与发行词法。
PLATFORM = [
    ("termux", "Termux 平台"), ("raspberrypi", "树莓派平台"), ("rpi3", "树莓派 3"),
    ("rpi4", "树莓派 4"), ("windows", "Windows 平台"), ("linux", "Linux 平台"),
    ("macos", "macOS 平台"), ("android", "Android 平台"), ("ios", "iOS 平台"),
    ("qemu", "QEMU 模拟器"), ("virt", "QEMU virt 机器"), ("sdcard", "SD 卡镜像"),
    ("iso", "ISO 镜像"), ("img", "RAW 镜像"), ("xz", "XZ 压缩"), ("zip", "ZIP 包"),
    ("tar.gz", "TAR.GZ 包"), ("asp", "Aster 应用包"), ("ase", "Aster 软件占位包"),
    ("aup", "Aster 更新包"), ("asepk", "ASEPKG 包容器"), ("elf", "ELF 可执行文件"),
    ("aarch64", "AArch64 架构"), ("arm64", "ARM64 架构"), ("x86_64", "x86_64 架构"),
    ("cross", "交叉编译"), ("sysroot", "编译根目录"), ("toolchain", "工具链"),
    ("ndk", "Native Development Kit"), ("sdk", "Software Development Kit"),
    ("kotlin", "Kotlin 语言"), ("c", "C 语言"), ("cpp", "C++ 语言"), ("asm", "汇编语言"),
    ("rust", "Rust 语言"), ("python", "Python 语言"), ("xing", "星语语言"),
    ("xui", "星芒 UI 语言"), ("xide", "星语工作台"), ("xingc", "星语编译器"),
    ("xingrun", "星语解释器"), ("xing-editor", "星语编写器"), ("xui.py", "XUI 编译器"),
    ("mkdist", "全量发行构建"), ("mksdk", "SDK 构建"), ("mkrelease", "发行包构建"),
    ("github-release", "GitHub Release"), ("pages", "GitHub Pages"), ("xmwx", "xmwx 主官网"),
    ("xmwx-star", "xmwx-star 规格站"), ("sha256", "SHA-256 校验"), ("verify", "校验资产"),
    ("install", "安装"), ("flash", "刷写"), ("boot", "启动"), ("vnc", "VNC 显示"),
    ("serial", "串口控制台"), ("kvm", "KVM 加速"), ("tcg", "TCG 模拟"),
    ("wpa2", "WPA2 无线认证"), ("sdhci", "SDHCI 主机控制器"), ("sdio", "SDIO 总线"),
    ("bcm43438", "BCM43438 无线芯片"), ("afs", "AsterFS 文件系统"), ("mbr", "MBR 分区表"),
    ("fat32", "FAT32 启动分区"), ("ext4", "ext4 文件系统"), ("virtio-blk", "VirtIO 块设备"),
]
add_many(PLATFORM, "platform", "platform", "native")

# 8) 编辑器与元语法。
EDITOR = [
    ("syntax-highlight", "语法高亮"), ("line-number", "行号"), ("current-line", "当前行"),
    ("bracket-match", "括号匹配"), ("auto-indent", "自动缩进"), ("code-fold", "代码折叠"),
    ("autocomplete", "自动补全"), ("signature-help", "函数签名提示"), ("hover-doc", "悬停文档"),
    ("diagnostic", "诊断信息"), ("lint", "静态检查"), ("format", "格式化"), ("refactor", "重构"),
    ("rename", "重命名"), ("find-replace", "查找替换"), ("goto-definition", "跳转定义"),
    ("outline", "符号大纲"), ("minimap", "缩略地图"), ("theme-dark", "深色编辑器主题"),
    ("theme-light", "浅色编辑器主题"), ("font-size", "编辑器字号"), ("tab-width", "缩进宽度"),
    ("encoding", "文件编码"), ("utf-8", "UTF-8 编码"), ("newline-lf", "LF 换行"),
    ("newline-crlf", "CRLF 换行"), ("save", "保存"), ("open", "打开"), ("close", "关闭"),
    ("run", "运行"), ("compile", "编译"), ("check", "检查"), ("build", "构建"),
    ("debug", "调试"), ("breakpoint", "断点"), ("watch", "监视变量"), ("console", "控制台"),
    ("terminal", "终端"), ("output", "输出面板"), ("problems", "问题面板"),
    ("status-bar", "状态栏"), ("language-server", "语言服务器"), ("lsp", "语言服务协议"),
    ("lexer", "词法分析器"), ("parser", "语法分析器"), ("ast", "抽象语法树"),
    ("token", "词法单元"), ("keyword", "关键字"), ("identifier", "标识符"),
    ("literal", "字面量"), ("comment", "注释"), ("string", "字符串词法"),
    ("number", "数字词法"), ("operator", "运算符词法"), ("punctuation", "标点词法"),
    ("ui-layout", "UI 布局词法"), ("responsive-layout", "响应式布局"),
]
add_many(EDITOR, "editor", "editor", "native")

# 9) 额外 UI 布局属性，保证布局词法覆盖常见声明式 UI 概念。
UI_EXTRA = [
    ("layout-direction", "布局方向"), ("main-axis", "主轴"), ("cross-axis", "交叉轴"),
    ("justify-content", "主轴对齐"), ("align-items", "交叉轴对齐"), ("align-self", "自身对齐"),
    ("flex-grow", "弹性增长"), ("flex-shrink", "弹性收缩"), ("flex-basis", "弹性基准"),
    ("grid-template", "网格模板"), ("grid-row", "网格行"), ("grid-column", "网格列"),
    ("grid-area", "网格区域"), ("gap-row", "行间距"), ("gap-column", "列间距"),
    ("padding-top", "上内边距"), ("padding-right", "右内边距"), ("padding-bottom", "下内边距"),
    ("padding-left", "左内边距"), ("margin-top", "上外边距"), ("margin-right", "右外边距"),
    ("margin-bottom", "下外边距"), ("margin-left", "左外边距"), ("border-width", "边框宽度"),
    ("border-radius", "圆角半径"), ("border-style", "边框样式"), ("box-shadow", "盒阴影"),
    ("z-index", "层叠顺序"), ("position", "定位方式"), ("top", "顶部位置"), ("left", "左侧位置"),
    ("right", "右侧位置"), ("bottom", "底部位置"), ("min-width", "最小宽度"),
    ("max-width", "最大宽度"), ("min-height", "最小高度"), ("max-height", "最大高度"),
    ("aspect-ratio", "宽高比"), ("object-fit", "图片填充方式"), ("text-overflow", "文本溢出"),
    ("white-space", "空白处理"), ("word-break", "断词规则"), ("line-clamp", "行数截断"),
    ("backdrop-filter", "背景模糊"), ("mix-blend-mode", "混合模式"), ("pointer-events", "指针事件"),
    ("user-select", "文本选择"), ("scroll-behavior", "滚动行为"), ("scroll-snap", "滚动吸附"),
    ("touch-action", "触摸动作"), ("safe-area", "安全区域"), ("viewport", "视口"),
    ("media-query", "媒体查询"), ("container-query", "容器查询"), ("breakpoint-sm", "小屏断点"),
    ("breakpoint-md", "中屏断点"), ("breakpoint-lg", "大屏断点"), ("breakpoint-xl", "超大屏断点"),
]
add_many(UI_EXTRA, "ui", "ui-property", "highlight")

LEXICON: list[dict[str, str]] = sorted(_ENTRIES, key=lambda e: (e["family"], e["lexeme"]))
LEXICON_BY_TOKEN = {e["lexeme"]: e for e in LEXICON}
LEXICON_COUNT = len(LEXICON)


def by_family() -> dict[str, list[dict[str, str]]]:
    out: dict[str, list[dict[str, str]]] = {k: [] for k in FAMILIES}
    for entry in LEXICON:
        out[entry["family"]].append(entry)
    return out


def markdown() -> str:
    lines = [
        f"# 星语 / 星芒 UI 词法目录 v{VERSION}",
        "",
        f"共 **{LEXICON_COUNT}** 个唯一词法符号。`native` 表示当前工具链已实现；"
        "`highlight` 表示编辑器、词法目录和文档已识别，运行时能力按版本逐步开放。",
        "",
    ]
    for family, title in FAMILIES.items():
        entries = by_family()[family]
        lines += [f"## {title}（{len(entries)}）", "", "| 词法 | 类型 | 状态 | 说明 |", "|---|---|---|---|"]
        for e in entries:
            lines.append(f"| `{e['lexeme']}` | {e['kind']} | {e['support']} | {e['description']} |")
        lines.append("")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    print(f"Xing Lexicon {VERSION}: {LEXICON_COUNT} tokens")
    for family, entries in by_family().items():
        print(f"  {family:9s} {len(entries):3d}  {FAMILIES[family]}")

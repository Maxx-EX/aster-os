# 星语 / 星芒 UI 词法目录 v1.0.6

共 **766** 个唯一词法符号。`native` 表示当前工具链已实现；`highlight` 表示编辑器、词法目录和文档已识别，运行时能力按版本逐步开放。

## 星语核心语法（88）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `alias` | keyword | highlight | 别名声明 |
| `and` | keyword | highlight | 逻辑与关键字 |
| `as` | keyword | highlight | 类型转换 |
| `assert` | keyword | highlight | 断言 |
| `async` | keyword | highlight | 异步函数 |
| `atomic` | keyword | highlight | 原子操作 |
| `await` | keyword | highlight | 等待异步结果 |
| `break` | keyword | native | 跳出循环 |
| `case` | keyword | highlight | switch 分支 |
| `catch` | keyword | highlight | 捕获异常 |
| `chan` | keyword | highlight | 通道类型 |
| `class` | keyword | highlight | 类声明 |
| `const` | keyword | highlight | 编译期常量 |
| `continue` | keyword | native | 进入下一轮循环 |
| `default` | keyword | highlight | switch 默认分支 |
| `defer` | keyword | highlight | 延迟执行 |
| `do` | keyword | native | do-while 循环 |
| `elif` | keyword | highlight | else if 的简写 |
| `else` | keyword | native | 条件否则分支 |
| `enum` | keyword | highlight | 枚举声明 |
| `export` | keyword | highlight | 导出符号 |
| `extern` | keyword | highlight | 外部函数 |
| `false` | keyword | native | 布尔假 |
| `finally` | keyword | highlight | 清理块 |
| `fn` | keyword | native | 声明函数 |
| `for` | keyword | native | C 风格三段循环 |
| `generic` | keyword | highlight | 泛型声明 |
| `go` | keyword | highlight | 并发启动 |
| `if` | keyword | native | 条件分支 |
| `impl` | keyword | highlight | 实现块 |
| `import` | keyword | highlight | 导入模块 |
| `in` | keyword | highlight | 成员判断 |
| `include` | keyword | highlight | 包含源码 |
| `inline` | keyword | highlight | 内联提示 |
| `interface` | keyword | highlight | 接口声明 |
| `is` | keyword | highlight | 类型判断 |
| `let` | keyword | native | 声明局部变量或定长数组 |
| `lock` | keyword | highlight | 临界区 |
| `loop` | keyword | native | 无限循环 |
| `map` | keyword | highlight | 键值映射 |
| `match` | keyword | highlight | 模式匹配 |
| `module` | keyword | highlight | 模块声明 |
| `mut` | keyword | highlight | 可变绑定 |
| `namespace` | keyword | highlight | 命名空间 |
| `new` | keyword | highlight | 构造对象 |
| `none` | keyword | highlight | 无值 |
| `not` | keyword | highlight | 逻辑非关键字 |
| `null` | keyword | highlight | 空值 |
| `optional` | keyword | highlight | 可空类型 |
| `or` | keyword | highlight | 逻辑或关键字 |
| `package` | keyword | highlight | 包声明 |
| `print` | keyword | native | 输出字符串和整数 |
| `priv` | keyword | highlight | 私有可见性 |
| `protected` | keyword | highlight | 受保护可见性 |
| `pub` | keyword | highlight | 公开可见性 |
| `raise` | keyword | highlight | 抛出异常别名 |
| `range` | keyword | highlight | 区间表达式 |
| `readonly` | keyword | highlight | 只读字段 |
| `record` | keyword | highlight | 记录类型 |
| `return` | keyword | native | 从函数返回 |
| `select` | keyword | highlight | 多路等待 |
| `self` | keyword | highlight | 当前对象 |
| `set` | keyword | highlight | 集合 |
| `sizeof` | keyword | highlight | 类型大小 |
| `some` | keyword | highlight | 可选值 |
| `spawn` | keyword | highlight | 启动任务 |
| `static` | keyword | highlight | 静态存储 |
| `struct` | keyword | highlight | 结构体声明 |
| `switch` | keyword | highlight | 多分支选择 |
| `this` | keyword | highlight | 当前对象别名 |
| `throw` | keyword | highlight | 抛出异常 |
| `trait` | keyword | highlight | 行为契约 |
| `true` | keyword | native | 布尔真 |
| `try` | keyword | highlight | 异常捕获块 |
| `tuple` | keyword | highlight | 元组 |
| `type` | keyword | highlight | 类型别名 |
| `typeof` | keyword | highlight | 运行时类型 |
| `union` | keyword | highlight | 联合体声明 |
| `unsafe` | keyword | highlight | 不安全块 |
| `use` | keyword | highlight | 引入命名空间 |
| `using` | keyword | highlight | 资源释放上下文 |
| `val` | keyword | highlight | 只读绑定 |
| `var` | keyword | highlight | 可变变量别名 |
| `when` | keyword | highlight | 匹配条件 |
| `where` | keyword | highlight | 泛型约束 |
| `while` | keyword | native | 前置条件循环 |
| `with` | keyword | highlight | 资源上下文 |
| `yield` | keyword | highlight | 生成器产出 |

## 类型与字面量（47）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `array` | type | highlight | 定长数组 |
| `bigint` | type | highlight | 任意精度整数 |
| `bool` | type | highlight | 布尔类型 |
| `bytes` | type | highlight | 字节数组 |
| `char` | type | highlight | 单字符 |
| `color` | type | highlight | 颜色值 |
| `datetime` | type | highlight | 日期时间 |
| `decimal` | type | highlight | 十进制高精度数 |
| `dict` | type | highlight | 字典 |
| `double` | type | highlight | 双精度浮点 |
| `duration` | type | highlight | 时间长度 |
| `error` | type | highlight | 错误类型 |
| `f32` | type | highlight | 32 位浮点 |
| `f64` | type | highlight | 64 位浮点 |
| `float` | type | highlight | 浮点别名 |
| `hashmap` | type | highlight | 哈希表 |
| `i16` | type | highlight | 16 位有符号整数 |
| `i32` | type | highlight | 32 位有符号整数 |
| `i64` | type | highlight | 64 位有符号整数 |
| `i8` | type | highlight | 8 位有符号整数 |
| `int` | type | highlight | 整数别名 |
| `isize` | type | highlight | 指针宽度有符号整数 |
| `json` | type | highlight | JSON 值 |
| `list` | type | highlight | 列表 |
| `mutref` | type | highlight | 可变引用 |
| `nil` | type | highlight | 空值 |
| `option` | type | highlight | 可选值 |
| `point` | type | highlight | 坐标点 |
| `pointer` | type | highlight | 裸指针 |
| `rect` | type | highlight | 矩形 |
| `ref` | type | highlight | 引用 |
| `regex` | type | highlight | 正则表达式 |
| `result` | type | highlight | 成功/失败结果 |
| `rune` | type | highlight | Unicode 码位 |
| `size` | type | highlight | 尺寸 |
| `slice` | type | highlight | 数组切片 |
| `str` | type | highlight | 字符串 |
| `string` | type | highlight | 可变字符串 |
| `u16` | type | highlight | 16 位无符号整数 |
| `u32` | type | highlight | 32 位无符号整数 |
| `u64` | type | highlight | 64 位无符号整数 |
| `u8` | type | highlight | 8 位无符号整数 |
| `usize` | type | highlight | 指针宽度无符号整数 |
| `uuid` | type | highlight | UUID |
| `vec` | type | highlight | 动态数组 |
| `void` | type | highlight | 无返回值 |
| `xml` | type | highlight | XML 节点 |

## 运算符与分隔符（68）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `!` | operator | native | 逻辑非 |
| `!=` | operator | native | 不等 |
| `"` | operator | native | 字符串字面量 |
| `#` | operator | native | 注释/预处理 |
| `$` | operator | native | 变量/宏前缀 |
| `%` | operator | native | 取模 |
| `%=` | operator | native | 取模赋值 |
| `&` | operator | native | 按位与 |
| `&&` | operator | native | 逻辑与 |
| `&=` | operator | native | 与赋值 |
| `&?` | operator | native | 安全引用 |
| `'` | operator | native | 字符字面量 |
| `(` | operator | native | 左括号 |
| `)` | operator | native | 右括号 |
| `*` | operator | native | 乘法 |
| `**` | operator | native | 幂运算 |
| `*=` | operator | native | 乘赋值 |
| `+` | operator | native | 加法/正号 |
| `++` | operator | native | 自增 |
| `+=` | operator | native | 加赋值 |
| `,` | operator | native | 参数/元素分隔 |
| `-` | operator | native | 减法/负号 |
| `--` | operator | native | 自减 |
| `-=` | operator | native | 减赋值 |
| `->` | operator | native | 函数返回/箭头 |
| `.` | operator | native | 成员访问 |
| `..` | operator | native | 区间起点 |
| `...` | operator | native | 可变参数 |
| `..=` | operator | native | 闭区间 |
| `/` | operator | native | 除法 |
| `//` | operator | native | 整除/注释 |
| `/=` | operator | native | 除赋值 |
| `:` | operator | native | 三元分支/标签 |
| `::` | operator | native | 命名空间路径 |
| `;` | operator | native | 语句结束 |
| `<` | operator | native | 小于 |
| `<-` | operator | native | 通道接收 |
| `<->` | operator | native | 双向绑定 |
| `<<` | operator | native | 左移 |
| `<<=` | operator | native | 左移赋值 |
| `<=` | operator | native | 小于等于 |
| `<=>` | operator | native | 三路比较 |
| `=` | operator | native | 赋值 |
| `==` | operator | native | 相等 |
| `=>` | operator | native | Lambda 箭头 |
| `=~` | operator | native | 正则匹配 |
| `>` | operator | native | 大于 |
| `>=` | operator | native | 大于等于 |
| `>>` | operator | native | 右移 |
| `>>=` | operator | native | 右移赋值 |
| `?` | operator | native | 三元条件 |
| `?.` | operator | native | 可选链 |
| `??` | operator | native | 空值合并 |
| `@` | operator | native | 装饰器/属性 |
| `[` | operator | native | 左方括号 |
| `\` | operator | native | 续行/转义 |
| `]` | operator | native | 右方括号 |
| `^` | operator | native | 按位异或 |
| `^=` | operator | native | 异或赋值 |
| ``` | operator | native | 模板字符串 |
| `{` | operator | native | 左花括号 |
| `|` | operator | native | 按位或 |
| `|=` | operator | native | 或赋值 |
| `|>` | operator | native | 管道 |
| `||` | operator | native | 逻辑或 |
| `}` | operator | native | 右花括号 |
| `~` | operator | native | 按位取反 |
| `~=` | operator | native | 近似相等 |

## 解释器内建函数（91）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `abs` | builtin | native | 绝对值 |
| `append` | builtin | native | 追加元素 |
| `append_file` | builtin | native | 追加文件 |
| `arch` | builtin | native | CPU 架构 |
| `args` | builtin | native | 命令行参数 |
| `assert_eq` | builtin | native | 断言相等 |
| `assert_true` | builtin | native | 断言为真 |
| `avg` | builtin | native | 平均值 |
| `base64_decode` | builtin | native | Base64 解码 |
| `base64_encode` | builtin | native | Base64 编码 |
| `ceil` | builtin | native | 向上取整 |
| `chdir` | builtin | native | 切换目录 |
| `clamp` | builtin | native | 区间限制 |
| `color_hex` | builtin | native | 十六进制颜色 |
| `color_rgb` | builtin | native | RGB 颜色 |
| `contains` | builtin | native | 包含判断 |
| `copy` | builtin | native | 浅拷贝 |
| `copy_file` | builtin | native | 复制文件 |
| `cwd` | builtin | native | 当前工作目录 |
| `debug` | builtin | native | 调试输出 |
| `deep_copy` | builtin | native | 深拷贝 |
| `delete` | builtin | native | 删除元素 |
| `dump_json` | builtin | native | 序列化 JSON |
| `ends_with` | builtin | native | 后缀判断 |
| `enumerate` | builtin | native | 带索引遍历 |
| `env` | builtin | native | 读取环境变量 |
| `equal` | builtin | native | 深度相等 |
| `exec` | builtin | native | 执行外部命令 |
| `exists` | builtin | native | 路径存在 |
| `exit` | builtin | native | 退出解释器 |
| `find` | builtin | native | 查找位置 |
| `floor` | builtin | native | 向下取整 |
| `format` | builtin | native | 格式化字符串 |
| `from_hex` | builtin | native | 十六进制转整数 |
| `get` | builtin | native | 安全取值 |
| `hash` | builtin | native | 通用哈希 |
| `input` | builtin | native | 读取一行输入 |
| `is_dir` | builtin | native | 是否目录 |
| `is_file` | builtin | native | 是否文件 |
| `is_none` | builtin | native | 空值判断 |
| `items` | builtin | native | 字典键值对 |
| `join` | builtin | native | 拼接字符串 |
| `keys` | builtin | native | 字典键 |
| `len` | builtin | native | 长度 |
| `list_dir` | builtin | native | 列目录 |
| `log_error` | builtin | native | 错误日志 |
| `log_info` | builtin | native | 信息日志 |
| `log_warn` | builtin | native | 警告日志 |
| `lower` | builtin | native | 转小写 |
| `max` | builtin | native | 最大值 |
| `md5` | builtin | native | MD5 摘要 |
| `min` | builtin | native | 最小值 |
| `mkdir` | builtin | native | 创建目录 |
| `now` | builtin | native | 当前时间戳 |
| `open` | builtin | native | 打开文件 |
| `panic` | builtin | native | 抛出运行时错误 |
| `parse_json` | builtin | native | 解析 JSON |
| `parse_xml` | builtin | native | 解析 XML |
| `platform` | builtin | native | 运行平台 |
| `pop` | builtin | native | 弹出元素 |
| `pow` | builtin | native | 幂 |
| `println` | builtin | native | 输出并换行 |
| `random` | builtin | native | 随机数 |
| `read_file` | builtin | native | 读取文件 |
| `remove` | builtin | native | 删除路径 |
| `rename` | builtin | native | 重命名 |
| `replace` | builtin | native | 替换子串 |
| `reverse` | builtin | native | 反转 |
| `round` | builtin | native | 四舍五入 |
| `run` | builtin | native | 运行子进程 |
| `seed` | builtin | native | 随机种子 |
| `sha256` | builtin | native | SHA-256 摘要 |
| `shell` | builtin | native | Shell 执行 |
| `sleep` | builtin | native | 休眠毫秒 |
| `sort` | builtin | native | 排序 |
| `split` | builtin | native | 分割字符串 |
| `sqrt` | builtin | native | 平方根 |
| `starts_with` | builtin | native | 前缀判断 |
| `substr` | builtin | native | 截取子串 |
| `sum` | builtin | native | 求和 |
| `to_hex` | builtin | native | 转十六进制 |
| `todo` | builtin | native | 未实现标记 |
| `trace` | builtin | native | 跟踪输出 |
| `trim` | builtin | native | 去除空白 |
| `type_of` | builtin | native | 运行时类型名 |
| `upper` | builtin | native | 转大写 |
| `url_decode` | builtin | native | URL 解码 |
| `url_encode` | builtin | native | URL 编码 |
| `values` | builtin | native | 字典值 |
| `write_file` | builtin | native | 写入文件 |
| `zip` | builtin | native | 并行遍历 |

## 标准库与系统接口（125）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `std.adc` | module | highlight | ADC |
| `std.alloc` | module | highlight | 分配器 |
| `std.android` | module | highlight | Android 适配 |
| `std.archive` | module | highlight | 压缩归档 |
| `std.args` | module | highlight | 命令行参数 |
| `std.array` | module | highlight | 数组 |
| `std.asm` | module | highlight | 汇编互操作 |
| `std.assert` | module | highlight | 断言 |
| `std.audio` | module | highlight | 音频 |
| `std.avp` | module | highlight | AVP 校验 |
| `std.bluetooth` | module | highlight | 蓝牙 |
| `std.boot` | module | highlight | 引导 |
| `std.c` | module | highlight | C 互操作 |
| `std.channel` | module | highlight | 通道 |
| `std.cross` | module | highlight | 交叉编译 |
| `std.crt` | module | highlight | C 运行时 |
| `std.crypto` | module | highlight | 加密 |
| `std.csv` | module | highlight | CSV |
| `std.dac` | module | highlight | DAC |
| `std.dhcp` | module | highlight | DHCP |
| `std.display` | module | highlight | 显示 |
| `std.dlopen` | module | highlight | 动态加载 |
| `std.dns` | module | highlight | DNS 解析 |
| `std.driver` | module | highlight | 驱动 |
| `std.elf` | module | highlight | ELF 加载 |
| `std.env` | module | highlight | 环境变量 |
| `std.ethernet` | module | highlight | 以太网 |
| `std.ffi` | module | highlight | 外部函数接口 |
| `std.fmt` | module | highlight | 格式化 |
| `std.font` | module | highlight | 字体 |
| `std.framebuffer` | module | highlight | 帧缓冲 |
| `std.fs` | module | highlight | 文件系统 |
| `std.fs.asterfs` | module | highlight | AsterFS |
| `std.ftp` | module | highlight | FTP |
| `std.gfx` | module | highlight | 图形 |
| `std.gpio` | module | highlight | GPIO |
| `std.gzip` | module | highlight | GZIP |
| `std.hash` | module | highlight | 哈希 |
| `std.http` | module | highlight | HTTP 客户端/服务端 |
| `std.http.client` | module | highlight | HTTP 客户端 |
| `std.http.server` | module | highlight | HTTP 服务 |
| `std.i2c` | module | highlight | I2C |
| `std.image` | module | highlight | 图像 |
| `std.input` | module | highlight | 输入设备 |
| `std.io` | module | highlight | 标准输入输出 |
| `std.ios` | module | highlight | iOS 适配 |
| `std.jni` | module | highlight | JNI |
| `std.json` | module | highlight | JSON |
| `std.kernel` | module | highlight | 内核接口 |
| `std.keyboard` | module | highlight | 键盘 |
| `std.kotlin` | module | highlight | Kotlin 互操作 |
| `std.ld` | module | highlight | 链接脚本 |
| `std.led` | module | highlight | LED |
| `std.libc` | module | highlight | AsterLibc |
| `std.linux` | module | highlight | Linux 适配 |
| `std.log` | module | highlight | 日志 |
| `std.macos` | module | highlight | macOS 适配 |
| `std.map` | module | highlight | 映射 |
| `std.math` | module | highlight | 数学 |
| `std.memory` | module | highlight | 内存管理 |
| `std.mouse` | module | highlight | 鼠标 |
| `std.mqtt` | module | highlight | MQTT |
| `std.ndk` | module | highlight | Android NDK |
| `std.net` | module | highlight | 网络 |
| `std.os` | module | highlight | 操作系统 |
| `std.path` | module | highlight | 路径 |
| `std.pkg` | module | highlight | 包管理 |
| `std.pkg.ase` | module | highlight | ASE 占位包 |
| `std.pkg.asepk` | module | highlight | ASEPKG 包格式 |
| `std.pkg.asp` | module | highlight | ASP 应用包 |
| `std.pkg.aup` | module | highlight | AUP 更新包 |
| `std.process` | module | highlight | 进程 |
| `std.pwm` | module | highlight | PWM |
| `std.qemu` | module | highlight | QEMU 适配 |
| `std.random` | module | highlight | 随机数 |
| `std.regex` | module | highlight | 正则 |
| `std.release` | module | highlight | 发行 |
| `std.rpi` | module | highlight | 树莓派适配 |
| `std.rtc` | module | highlight | 实时时钟 |
| `std.rust` | module | highlight | Rust 互操作 |
| `std.sdhci` | module | highlight | SDHCI 控制器 |
| `std.sdio` | module | highlight | SDIO 总线 |
| `std.sdk` | module | highlight | Aster SDK |
| `std.sensor` | module | highlight | 传感器 |
| `std.serial` | module | highlight | 串口通信 |
| `std.set` | module | highlight | 集合 |
| `std.shared` | module | highlight | 共享库 |
| `std.sign` | module | highlight | 签名 |
| `std.socket` | module | highlight | 套接字 |
| `std.spi` | module | highlight | SPI |
| `std.string` | module | highlight | 字符串 |
| `std.sync` | module | highlight | 同步原语 |
| `std.syscall` | module | highlight | 系统调用 |
| `std.tar` | module | highlight | TAR |
| `std.tcp` | module | highlight | TCP 套接字 |
| `std.termux` | module | highlight | Termux 适配 |
| `std.test` | module | highlight | 测试框架 |
| `std.thread` | module | highlight | 线程 |
| `std.time` | module | highlight | 时间 |
| `std.tls` | module | highlight | TLS 加密 |
| `std.toml` | module | highlight | TOML |
| `std.toolchain` | module | highlight | 工具链 |
| `std.touch` | module | highlight | 触摸 |
| `std.uart` | module | highlight | 串口 |
| `std.udp` | module | highlight | UDP 套接字 |
| `std.ui` | module | highlight | UI 运行时 |
| `std.unit` | module | highlight | 单元测试 |
| `std.update` | module | highlight | 更新 |
| `std.usb` | module | highlight | USB |
| `std.vec` | module | highlight | 动态数组 |
| `std.video` | module | highlight | 视频 |
| `std.virtio` | module | highlight | VirtIO |
| `std.wasm` | module | highlight | WebAssembly |
| `std.web` | module | highlight | Web 适配 |
| `std.website` | module | highlight | 官网同步 |
| `std.websocket` | module | highlight | WebSocket |
| `std.wifi` | module | highlight | WiFi |
| `std.window` | module | highlight | 窗口 |
| `std.windows` | module | highlight | Windows 适配 |
| `std.xml` | module | highlight | XML |
| `std.xui` | module | highlight | 星芒 UI |
| `std.xz` | module | highlight | XZ |
| `std.yaml` | module | highlight | YAML |
| `std.zip` | module | highlight | ZIP |
| `std.zstd` | module | highlight | ZSTD |

## 星芒 UI 布局词法（233）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `absolute` | ui-token | native | 绝对定位 |
| `accent` | ui-token | native | 强调色 |
| `access_key` | ui-token | native | 访问键 |
| `active` | ui-token | native | 激活状态 |
| `align` | ui-token | native | 对齐方式 |
| `align-items` | ui-property | highlight | 交叉轴对齐 |
| `align-self` | ui-property | highlight | 自身对齐 |
| `anchor` | ui-token | native | 锚点 |
| `animation` | ui-token | native | 动画 |
| `aspect-ratio` | ui-property | highlight | 宽高比 |
| `avatar` | ui-token | native | 头像 |
| `backdrop-filter` | ui-property | highlight | 背景模糊 |
| `background` | ui-token | native | 背景属性 |
| `badge` | ui-token | native | 角标 |
| `bg` | ui-token | native | 背景色 |
| `bind` | ui-token | native | 数据绑定 |
| `blur` | ui-token | native | 模糊 |
| `border` | ui-token | native | 边框 |
| `border-radius` | ui-property | highlight | 圆角半径 |
| `border-style` | ui-property | highlight | 边框样式 |
| `border-width` | ui-property | highlight | 边框宽度 |
| `border_color` | ui-token | native | 边框色 |
| `bottom` | ui-token | native | 底部对齐 |
| `box-shadow` | ui-property | highlight | 盒阴影 |
| `breakpoint` | ui-token | native | 断点 |
| `breakpoint-lg` | ui-property | highlight | 大屏断点 |
| `breakpoint-md` | ui-property | highlight | 中屏断点 |
| `breakpoint-sm` | ui-property | highlight | 小屏断点 |
| `breakpoint-xl` | ui-property | highlight | 超大屏断点 |
| `button` | ui-token | native | 按钮 |
| `canvas` | ui-token | native | 画布 |
| `card` | ui-token | native | 圆角卡片 |
| `cell` | ui-token | native | 单元格 |
| `center` | ui-token | native | 居中 |
| `checkbox` | ui-token | native | 复选框 |
| `checked` | ui-token | native | 选中状态 |
| `chip` | ui-token | native | 标签芯片 |
| `circle` | ui-token | native | 圆形 |
| `clip` | ui-token | native | 裁剪 |
| `collapsed` | ui-token | native | 折叠状态 |
| `column` | ui-token | native | 列布局 |
| `component` | ui-token | native | 组件 |
| `computed` | ui-token | native | 计算属性 |
| `constraint` | ui-token | native | 约束布局 |
| `container-query` | ui-property | highlight | 容器查询 |
| `cross-axis` | ui-property | highlight | 交叉轴 |
| `cursor` | ui-token | native | 鼠标指针 |
| `danger` | ui-token | native | 危险色 |
| `dark` | ui-token | native | 深色主题 |
| `density` | ui-token | native | 密度 |
| `dialog` | ui-token | native | 对话框 |
| `disabled` | ui-token | native | 禁用状态 |
| `divider` | ui-token | native | 分割线 |
| `dock` | ui-token | native | 停靠栏 |
| `double_click` | ui-token | native | 双击 |
| `drag` | ui-token | native | 拖拽 |
| `drop` | ui-token | native | 放置 |
| `easing` | ui-token | native | 缓动函数 |
| `ellipse` | ui-token | native | 椭圆 |
| `ellipsis` | ui-token | native | 省略号 |
| `emit` | ui-token | native | 发送事件 |
| `enabled` | ui-token | native | 可用状态 |
| `end` | ui-token | native | 容器结束 |
| `event` | ui-token | native | 事件 |
| `expanded` | ui-token | native | 展开状态 |
| `fill` | ui-token | native | 填满父容器 |
| `filter` | ui-token | native | 过滤器 |
| `fixed` | ui-token | native | 固定定位 |
| `flex` | ui-token | native | 弹性比例 |
| `flex-basis` | ui-property | highlight | 弹性基准 |
| `flex-grow` | ui-property | highlight | 弹性增长 |
| `flex-shrink` | ui-property | highlight | 弹性收缩 |
| `flexbox` | ui-token | native | 弹性盒 |
| `flow` | ui-token | native | 流式布局 |
| `focus` | ui-token | native | 焦点状态 |
| `font` | ui-token | native | 字体 |
| `font_family` | ui-token | native | 字体族 |
| `font_size` | ui-token | native | 字号 |
| `font_weight` | ui-token | native | 字重 |
| `footer` | ui-token | native | 状态栏纵坐标 |
| `foreground` | ui-token | native | 前景属性 |
| `gap` | ui-token | native | 子项间距 |
| `gap-column` | ui-property | highlight | 列间距 |
| `gap-row` | ui-property | highlight | 行间距 |
| `gradient` | ui-token | native | 渐变 |
| `grid` | ui-token | native | 网格容器 |
| `grid-area` | ui-property | highlight | 网格区域 |
| `grid-column` | ui-property | highlight | 网格列 |
| `grid-row` | ui-property | highlight | 网格行 |
| `grid-template` | ui-property | highlight | 网格模板 |
| `group` | ui-token | native | 分组 |
| `h` | ui-token | native | 高度简写 |
| `hbox` | ui-token | native | 水平容器 |
| `header` | ui-token | native | 表头 |
| `height` | ui-token | native | 高度 |
| `hover` | ui-token | native | 悬停状态 |
| `icon` | ui-token | native | 图标占位 |
| `image` | ui-token | native | 图片占位 |
| `info` | ui-token | native | 信息色 |
| `justify-content` | ui-property | highlight | 主轴对齐 |
| `keyframe` | ui-token | native | 关键帧 |
| `label` | ui-token | native | 文本标签 |
| `layout` | ui-token | native | 布局模式 |
| `layout-direction` | ui-property | highlight | 布局方向 |
| `lazy_load` | ui-token | native | 懒加载 |
| `left` | ui-token | native | 左对齐 |
| `letter_spacing` | ui-token | native | 字间距 |
| `light` | ui-token | native | 浅色主题 |
| `line` | ui-token | native | 直线 |
| `line-clamp` | ui-property | highlight | 行数截断 |
| `line_height` | ui-token | native | 行高 |
| `long_press` | ui-token | native | 长按 |
| `main-axis` | ui-property | highlight | 主轴 |
| `margin` | ui-token | native | 外边距 |
| `margin-bottom` | ui-property | highlight | 下外边距 |
| `margin-left` | ui-property | highlight | 左外边距 |
| `margin-right` | ui-property | highlight | 右外边距 |
| `margin-top` | ui-property | highlight | 上外边距 |
| `max-height` | ui-property | highlight | 最大高度 |
| `max-width` | ui-property | highlight | 最大宽度 |
| `media-query` | ui-property | highlight | 媒体查询 |
| `menu` | ui-token | native | 菜单 |
| `menubar` | ui-token | native | 菜单栏 |
| `min-height` | ui-property | highlight | 最小高度 |
| `min-width` | ui-property | highlight | 最小宽度 |
| `mix-blend-mode` | ui-property | highlight | 混合模式 |
| `modal` | ui-token | native | 模态框 |
| `model` | ui-token | native | 数据模型 |
| `move` | ui-token | native | 移动 |
| `navbar` | ui-token | native | 导航栏 |
| `object-fit` | ui-property | highlight | 图片填充方式 |
| `on_change` | ui-token | native | 变化事件 |
| `on_click` | ui-token | native | 点击事件 |
| `on_input` | ui-token | native | 输入事件 |
| `on_key` | ui-token | native | 键盘事件 |
| `on_load` | ui-token | native | 加载事件 |
| `on_pointer` | ui-token | native | 指针事件 |
| `on_resize` | ui-token | native | 尺寸变化 |
| `on_scroll` | ui-token | native | 滚动事件 |
| `on_submit` | ui-token | native | 提交事件 |
| `opacity` | ui-token | native | 透明度 |
| `outline` | ui-token | native | 描边色 |
| `overflow` | ui-token | native | 溢出处理 |
| `padding` | ui-token | native | 内边距 |
| `padding-bottom` | ui-property | highlight | 下内边距 |
| `padding-left` | ui-property | highlight | 左内边距 |
| `padding-right` | ui-property | highlight | 右内边距 |
| `padding-top` | ui-property | highlight | 上内边距 |
| `pagination` | ui-token | native | 分页 |
| `panel` | ui-token | native | 面板 |
| `path` | ui-token | native | 矢量路径 |
| `pinch` | ui-token | native | 捏合手势 |
| `placeholder` | ui-token | native | 占位文本 |
| `pointer-events` | ui-property | highlight | 指针事件 |
| `polygon` | ui-token | native | 多边形 |
| `popup` | ui-token | native | 弹出层 |
| `position` | ui-property | highlight | 定位方式 |
| `pressed` | ui-token | native | 按下状态 |
| `primary` | ui-token | native | 主色 |
| `progress` | ui-token | native | 进度条 |
| `props` | ui-token | native | 属性 |
| `radius` | ui-token | native | 圆角半径 |
| `reactive` | ui-token | native | 响应式 |
| `relative` | ui-token | native | 相对定位 |
| `resize` | ui-token | native | 调整大小 |
| `responsive` | ui-token | native | 响应式 |
| `right` | ui-token | native | 右对齐 |
| `rotate` | ui-token | native | 旋转 |
| `row` | ui-token | native | 行布局 |
| `safe-area` | ui-property | highlight | 安全区域 |
| `scale` | ui-token | native | 缩放 |
| `scroll` | ui-token | native | 滚动区域 |
| `scroll-behavior` | ui-property | highlight | 滚动行为 |
| `scroll-snap` | ui-property | highlight | 滚动吸附 |
| `scrollbar` | ui-token | native | 滚动条 |
| `search` | ui-token | native | 搜索框 |
| `secondary` | ui-token | native | 辅助色 |
| `section` | ui-token | native | 分区 |
| `selected` | ui-token | native | 选中状态 |
| `separator` | ui-token | native | 分隔符 |
| `shadow` | ui-token | native | 阴影 |
| `shape` | ui-token | native | 形状 |
| `shortcut` | ui-token | native | 快捷键 |
| `sidebar` | ui-token | native | 侧栏 |
| `slider` | ui-token | native | 滑杆 |
| `slot` | ui-token | native | 插槽 |
| `spacer` | ui-token | native | 弹性空白 |
| `spacing` | ui-token | native | 间距 |
| `stack` | ui-token | native | 层叠布局 |
| `state` | ui-token | native | 状态 |
| `statusbar` | ui-token | native | 状态栏 |
| `store` | ui-token | native | 状态仓库 |
| `success` | ui-token | native | 成功色 |
| `surface` | ui-token | native | 表面色 |
| `swipe` | ui-token | native | 滑动手势 |
| `tab_index` | ui-token | native | 焦点顺序 |
| `table` | ui-token | native | 表格 |
| `tabs` | ui-token | native | 选项卡 |
| `template` | ui-token | native | 模板 |
| `text` | ui-token | native | 正文文本 |
| `text-overflow` | ui-property | highlight | 文本溢出 |
| `text_align` | ui-token | native | 文本对齐 |
| `text_disabled` | ui-token | native | 禁用文本色 |
| `text_primary` | ui-token | native | 主文本色 |
| `text_secondary` | ui-token | native | 次文本色 |
| `text_wrap` | ui-token | native | 文本换行 |
| `theme` | ui-token | native | 主题 |
| `title` | ui-token | native | 标题文本 |
| `toolbar` | ui-token | native | 工具栏 |
| `tooltip` | ui-token | native | 提示气泡 |
| `top` | ui-token | native | 顶部对齐 |
| `touch-action` | ui-property | highlight | 触摸动作 |
| `transform` | ui-token | native | 变换 |
| `transition` | ui-token | native | 过渡 |
| `translate` | ui-token | native | 平移 |
| `user-select` | ui-property | highlight | 文本选择 |
| `value` | ui-token | native | 数值 |
| `vbox` | ui-token | native | 垂直容器 |
| `viewport` | ui-property | highlight | 视口 |
| `virtual_list` | ui-token | native | 虚拟列表 |
| `visible` | ui-token | native | 可见性 |
| `w` | ui-token | native | 宽度简写 |
| `warning` | ui-token | native | 警告色 |
| `watch` | ui-token | native | 监听变化 |
| `weight` | ui-token | native | 布局权重 |
| `white-space` | ui-property | highlight | 空白处理 |
| `width` | ui-token | native | 宽度 |
| `window` | ui-token | native | 窗口根节点 |
| `word-break` | ui-property | highlight | 断词规则 |
| `wrap` | ui-token | native | 自动换行 |
| `x` | ui-token | native | 横坐标 |
| `y` | ui-token | native | 纵坐标 |
| `z-index` | ui-property | highlight | 层叠顺序 |

## 平台与工具链（66）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `aarch64` | platform | native | AArch64 架构 |
| `afs` | platform | native | AsterFS 文件系统 |
| `android` | platform | native | Android 平台 |
| `arm64` | platform | native | ARM64 架构 |
| `ase` | platform | native | Aster 软件占位包 |
| `asepk` | platform | native | ASEPKG 包容器 |
| `asm` | platform | native | 汇编语言 |
| `asp` | platform | native | Aster 应用包 |
| `aup` | platform | native | Aster 更新包 |
| `bcm43438` | platform | native | BCM43438 无线芯片 |
| `boot` | platform | native | 启动 |
| `c` | platform | native | C 语言 |
| `cpp` | platform | native | C++ 语言 |
| `cross` | platform | native | 交叉编译 |
| `elf` | platform | native | ELF 可执行文件 |
| `ext4` | platform | native | ext4 文件系统 |
| `fat32` | platform | native | FAT32 启动分区 |
| `flash` | platform | native | 刷写 |
| `github-release` | platform | native | GitHub Release |
| `img` | platform | native | RAW 镜像 |
| `install` | platform | native | 安装 |
| `ios` | platform | native | iOS 平台 |
| `iso` | platform | native | ISO 镜像 |
| `kotlin` | platform | native | Kotlin 语言 |
| `kvm` | platform | native | KVM 加速 |
| `linux` | platform | native | Linux 平台 |
| `macos` | platform | native | macOS 平台 |
| `mbr` | platform | native | MBR 分区表 |
| `mkdist` | platform | native | 全量发行构建 |
| `mkrelease` | platform | native | 发行包构建 |
| `mksdk` | platform | native | SDK 构建 |
| `ndk` | platform | native | Native Development Kit |
| `pages` | platform | native | GitHub Pages |
| `python` | platform | native | Python 语言 |
| `qemu` | platform | native | QEMU 模拟器 |
| `raspberrypi` | platform | native | 树莓派平台 |
| `rpi3` | platform | native | 树莓派 3 |
| `rpi4` | platform | native | 树莓派 4 |
| `rust` | platform | native | Rust 语言 |
| `sdcard` | platform | native | SD 卡镜像 |
| `sdhci` | platform | native | SDHCI 主机控制器 |
| `sdio` | platform | native | SDIO 总线 |
| `sdk` | platform | native | Software Development Kit |
| `serial` | platform | native | 串口控制台 |
| `sysroot` | platform | native | 编译根目录 |
| `tar.gz` | platform | native | TAR.GZ 包 |
| `tcg` | platform | native | TCG 模拟 |
| `termux` | platform | native | Termux 平台 |
| `toolchain` | platform | native | 工具链 |
| `verify` | platform | native | 校验资产 |
| `virt` | platform | native | QEMU virt 机器 |
| `virtio-blk` | platform | native | VirtIO 块设备 |
| `vnc` | platform | native | VNC 显示 |
| `windows` | platform | native | Windows 平台 |
| `wpa2` | platform | native | WPA2 无线认证 |
| `x86_64` | platform | native | x86_64 架构 |
| `xide` | platform | native | 星语工作台 |
| `xing` | platform | native | 星语语言 |
| `xing-editor` | platform | native | 星语编写器 |
| `xingc` | platform | native | 星语编译器 |
| `xingrun` | platform | native | 星语解释器 |
| `xmwx` | platform | native | xmwx 主官网 |
| `xmwx-star` | platform | native | xmwx-star 规格站 |
| `xui` | platform | native | 星芒 UI 语言 |
| `xui.py` | platform | native | XUI 编译器 |
| `xz` | platform | native | XZ 压缩 |

## 编辑器与元语法（48）

| 词法 | 类型 | 状态 | 说明 |
|---|---|---|---|
| `ast` | editor | native | 抽象语法树 |
| `auto-indent` | editor | native | 自动缩进 |
| `autocomplete` | editor | native | 自动补全 |
| `bracket-match` | editor | native | 括号匹配 |
| `build` | editor | native | 构建 |
| `check` | editor | native | 检查 |
| `close` | editor | native | 关闭 |
| `code-fold` | editor | native | 代码折叠 |
| `comment` | editor | native | 注释 |
| `compile` | editor | native | 编译 |
| `console` | editor | native | 控制台 |
| `current-line` | editor | native | 当前行 |
| `diagnostic` | editor | native | 诊断信息 |
| `encoding` | editor | native | 文件编码 |
| `find-replace` | editor | native | 查找替换 |
| `font-size` | editor | native | 编辑器字号 |
| `goto-definition` | editor | native | 跳转定义 |
| `hover-doc` | editor | native | 悬停文档 |
| `identifier` | editor | native | 标识符 |
| `keyword` | editor | native | 关键字 |
| `language-server` | editor | native | 语言服务器 |
| `lexer` | editor | native | 词法分析器 |
| `line-number` | editor | native | 行号 |
| `lint` | editor | native | 静态检查 |
| `literal` | editor | native | 字面量 |
| `lsp` | editor | native | 语言服务协议 |
| `minimap` | editor | native | 缩略地图 |
| `newline-crlf` | editor | native | CRLF 换行 |
| `newline-lf` | editor | native | LF 换行 |
| `number` | editor | native | 数字词法 |
| `operator` | editor | native | 运算符词法 |
| `output` | editor | native | 输出面板 |
| `parser` | editor | native | 语法分析器 |
| `problems` | editor | native | 问题面板 |
| `punctuation` | editor | native | 标点词法 |
| `refactor` | editor | native | 重构 |
| `responsive-layout` | editor | native | 响应式布局 |
| `save` | editor | native | 保存 |
| `signature-help` | editor | native | 函数签名提示 |
| `status-bar` | editor | native | 状态栏 |
| `syntax-highlight` | editor | native | 语法高亮 |
| `tab-width` | editor | native | 缩进宽度 |
| `terminal` | editor | native | 终端 |
| `theme-dark` | editor | native | 深色编辑器主题 |
| `theme-light` | editor | native | 浅色编辑器主题 |
| `token` | editor | native | 词法单元 |
| `ui-layout` | editor | native | UI 布局词法 |
| `utf-8` | editor | native | UTF-8 编码 |


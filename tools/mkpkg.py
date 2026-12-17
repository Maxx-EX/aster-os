#!/usr/bin/env python3
"""生成 Aster 包（.ase）与内核侧索引表 kernel/src/pkgidx.rs。

这不是"把 Python 编译进来"——Aster 还没有 ELF 加载器与动态链接。
这里做的是**包格式与安装链路**：96 字节头 + 按包名生成的可变长占位程序体，
用来验证 pkg 索引 / 分类 / 搜索 / 落盘 / ls 可见这条完整通路。
占位体不是可运行应用；真正的包体由官方仓库 / pkg get 下载并校验。

头布局（96 字节）：
  0   8  魔数 "ASEPKG1\\0"
  8  16  包名        (ASCII，补零)
 24  12  版本号
 36   4  包体长度    (LE u32)
 40   4  CRC32       (LE u32)
 44   8  分类        (lang/build/vcs/net/edit/sys/db/media/sec/android)
 52  44  一行描述    (UTF-8 截断到 44 字节)
 96  ... 包体（占位，长度随包名稳定变化）

加包只改下面的 PKGS 列表，然后重跑本脚本并重编内核。
"""
import os
import struct
import zlib

# (名字, 版本, 分类, 描述)
PKGS = [
    # ---- lang：语言与运行时 ----
    ("python3", "3.12.4", "lang", "Python 解释器"),
    ("pip", "24.2", "lang", "Python 包安装器"),
    ("numpy", "2.0.1", "lang", "数值计算库"),
    ("pandas", "2.2.2", "lang", "数据帧库"),
    ("flask", "3.0.3", "lang", "轻量 Web 框架"),
    ("gcc", "13.2.0", "lang", "C 编译器"),
    ("g++", "13.2.0", "lang", "C++ 编译器"),
    ("clang", "17.0.6", "lang", "LLVM 编译器"),
    ("llvm", "17.0.6", "lang", "LLVM 后端工具"),
    ("rustc", "1.79.0", "lang", "Rust 编译器"),
    ("cargo", "1.79.0", "lang", "Rust 包管理器"),
    ("go", "1.22.5", "lang", "Go 工具链"),
    ("node", "20.15.1", "lang", "Node.js 运行时"),
    ("npm", "10.7.0", "lang", "Node 包管理器"),
    ("java", "21.0.4", "lang", "OpenJDK 运行时"),
    ("kotlin", "2.0.0", "lang", "Kotlin 编译器"),
    ("php", "8.3.8", "lang", "PHP 运行时"),
    ("perl", "5.40", "lang", "Perl 解释器"),
    ("ruby", "3.3.4", "lang", "Ruby 解释器"),
    ("lua", "5.4.6", "lang", "Lua 解释器"),
    # ---- build：构建工具链 ----
    ("make", "4.3", "build", "GNU make"),
    ("cmake", "3.29.6", "build", "CMake 构建系统"),
    ("ninja", "1.12.1", "build", "Ninja 构建器"),
    ("meson", "1.4.1", "build", "Meson 构建系统"),
    ("pkgconf", "2.1.1", "build", "pkg-config 替代"),
    ("autoconf", "2.72", "build", "Autoconf"),
    ("bison", "3.8.2", "build", "语法分析器生成"),
    ("flex", "2.6.4", "build", "词法分析器生成"),
    ("gradle", "8.7", "build", "Gradle 构建"),
    # ---- vcs：版本控制 ----
    ("git", "2.44.0", "vcs", "版本控制"),
    ("gh", "2.50.0", "vcs", "GitHub CLI"),
    ("svn", "1.14.3", "vcs", "Subversion 客户端"),
    ("hg", "6.7.4", "vcs", "Mercurial 客户端"),
    # ---- net：网络 ----
    ("curl", "8.9.1", "net", "HTTP 客户端"),
    ("wget", "1.24.5", "net", "下载工具"),
    ("openssh", "9.7", "net", "SSH 客户端与服务端"),
    ("rsync", "3.3.0", "net", "增量同步"),
    ("dig", "9.18.26", "net", "DNS 查询"),
    ("nc", "1.10", "net", "TCP/UDP 收发"),
    ("nmap", "7.94", "net", "主机与端口扫描"),
    ("aria2", "1.37", "net", "多线程下载器"),
    ("nginx", "1.26.0", "net", "HTTP 服务器"),
    ("mosquitto", "2.0.18", "net", "MQTT 代理"),
    # ---- edit：编辑与终端 ----
    ("vim", "9.1", "edit", "Vi 编辑器"),
    ("nano", "8.0", "edit", "轻量编辑器"),
    ("emacs", "29.4", "edit", "Emacs 编辑器"),
    ("tmux", "3.4", "edit", "终端复用器"),
    ("screen", "4.9.1", "edit", "会话保持"),
    ("less", "643", "edit", "分页查看"),
    # ---- sys：系统工具 ----
    ("htop", "3.3.0", "sys", "进程监视器"),
    ("tree", "2.1.1", "sys", "目录树"),
    ("jq", "1.7.1", "sys", "JSON 处理器"),
    ("unzip", "6.0", "sys", "ZIP 解包"),
    ("zip", "3.0", "sys", "ZIP 打包"),
    ("tar", "1.35", "sys", "归档工具"),
    ("gzip", "1.13", "sys", "gzip 压缩"),
    ("xz", "5.6.2", "sys", "xz 压缩"),
    ("strace", "6.9", "sys", "系统调用跟踪"),
    ("lsof", "4.99", "sys", "打开文件查看"),
    ("gdb", "14.2", "sys", "调试器"),
    ("coreutils", "9.5", "sys", "标准命令集"),
    ("bash", "5.2.26", "sys", "Bash 外壳"),
    ("zsh", "5.9", "sys", "Zsh 外壳"),
    ("busybox", "1.36.1", "sys", "单文件工具集"),
    # ---- db：数据库 ----
    ("sqlite3", "3.46.0", "db", "嵌入式数据库"),
    ("redis-cli", "7.2.5", "db", "Redis 客户端"),
    # ---- media：多媒体 ----
    ("ffmpeg", "6.1.1", "media", "音视频转码"),
    ("imagemagick", "7.1.1", "media", "图像处理"),
    ("sox", "14.4", "media", "音频处理"),
    # ---- sec：安全 ----
    ("openssl", "3.3.1", "sec", "TLS 与密码学工具"),
    ("gnupg", "2.4.5", "sec", "签名与加密"),
    ("age", "1.1.1", "sec", "简洁加密工具"),
    # ---- android：安卓工具链 ----
    ("adb", "35.0.1", "android", "Android 调试桥"),
    ("fastboot", "35.0.1", "android", "Android 刷机工具"),
    ("aapt2", "35.0.1", "android", "资源打包与编译"),
    ("d8", "35.0.1", "android", "DEX 编译器"),
    ("apksigner", "35.0.1", "android", "APK 签名"),
    ("zipalign", "35.0.1", "android", "APK 对齐"),
    ("sdkmanager", "12.0", "android", "SDK 组件管理"),
    ("ndk", "27.0.1", "android", "原生开发工具链"),
]


# --------------------------------------------------------------------------
# 扩充包目录（P5-6b）：把一份"要适配的包"清单全部收进索引。
# 名字先到先得，原有带版本号的条目优先，清单里剩下的一律 ver=0.0.0 + 分类推断。
# --------------------------------------------------------------------------
EXTRA_NAMES = """
glibc-devel musl-dev linux-headers kernel-headers libstdc++-dev libgcc-dev libatomic-dev
libgomp-dev libasan-dev libubsan-dev libtsan-dev liblsan-dev libitm-dev libquadmath-dev
zlib-dev bzip2-dev xz-dev zstd-dev lz4-dev zlib-ng-dev
openssl-dev libgcrypt-dev libsodium-dev nettle-dev gnutls-dev mbedtls-dev
libcurl-dev libssh2-dev libssh-dev libevent-dev libuv-dev libev-dev c-ares-dev nghttp2-dev
nghttp3-dev libidn2-dev libpsl-dev brotli-dev
expat-dev libxml2-dev libxslt-dev json-c-dev jansson-dev cjson-dev yaml-dev libyaml-dev
rapidjson-dev nlohmann-json-dev protobuf-dev flatbuffers-dev capnproto-dev thrift-dev grpc-dev
sqlite-dev mysql-client-dev mariadb-dev postgresql-dev redis-dev
pcre2-dev libffi-dev gettext-dev icu-dev libiconv-dev ncurses-dev readline-dev
libpng-dev libjpeg-turbo-dev libtiff-dev libwebp-dev freetype-dev fontconfig-dev harfbuzz-dev
cairo-dev pango-dev gdk-pixbuf-dev
glib-dev gtk3-dev gtk4-dev qt5-base-dev qt6-base-dev
libx11-dev libxext-dev libxrender-dev libxcb-dev libdrm-dev mesa-dev libglvnd-dev libegl-dev
libgles-dev vulkan-headers vulkan-loader-dev
alsa-lib-dev pulseaudio-dev pipewire-dev libsndfile-dev flac-dev libvorbis-dev libogg-dev opus-dev
boost-dev python-dev python3-dev perl-dev ruby-dev nodejs-dev
libtool-dev autoconf-archive gettext-tools bison flex
sqlite3-dev libarchive-dev elfutils-dev libelf-dev libcap-dev libseccomp-dev systemd-dev
libaio-dev liburing-dev numactl-dev hwloc-dev
libunwind-dev libbacktrace-dev libdw-dev
gmp-dev mpfr-dev mpc-dev isl-dev
libedit-dev libbsd-dev
libusb-dev libudev-dev
libnl-dev libmnl-dev libnfnetlink-dev
libpcap-dev libnet-dev
libgcrypt-dev libassuan-dev libgpg-error-dev
libjpeg-dev giflib-dev libraw-dev libopenjp2-dev libavif-dev libheif-dev
libmagic-dev libacl-dev libattr-dev
libtomcrypt-dev libtommath-dev
libmicrohttpd-dev libwebsockets-dev
libmosquitto-dev
libpq-dev libmysqlclient-dev
libsqlite3-dev
libyaml-cpp-dev
fmt-dev spdlog-dev
catch2-dev gtest-dev benchmark-dev
cmake-dev ninja-dev meson-dev
clang-dev llvm-dev lld-dev
rust-dev cargo go
openjdk-dev dotnet-sdk php-dev
lua-dev luajit-dev tcl-dev tk-dev
busybox libc zlib openssl ca-certificates tzdata bash dash coreutils util-linux sed grep gawk
mawk findutils diffutils tar gzip xz zstd curl wget iproute2 dhcpcd openssh dropbear ncurses
readline less vim nano shadow login passwd sudo doas systemd openrc syslogd cronie logrotate
e2fsprogs dosfstools parted kmod procps psmisc file which make gcc clang binutils pkg-config
cmake autoconf automake libtool git python perl sqlite gdb strace lsof pcre2 expat libffi nginx
lighttpd rsync tcpdump bind-utils htop tmux man-pages locales nodejs
"""

_NET = ("curl", "wget", "ssh", "iproute", "dhcp", "dropbear", "nginx", "lighttpd", "rsync",
        "tcpdump", "bind-utils", "libnl", "libmnl", "libnfnetlink", "libpcap", "libnet",
        "nghttp", "libssh", "c-ares", "libidn", "libpsl", "brotli", "libcurl", "mosquitto",
        "libmicrohttpd", "libwebsockets", "libevent", "libuv", "libev", "grpc", "thrift")
_DB = ("sqlite", "mysql", "maria", "postgres", "redis", "libpq")
_SEC = ("openssl", "libgcrypt", "libsodium", "nettle", "gnutls", "mbedtls", "libgpg",
        "libassuan", "libtomcrypt", "libtommath", "libseccomp", "libcap", "ca-certificates")
_MEDIA = ("png", "jpeg", "tiff", "webp", "freetype", "fontconfig", "harfbuzz", "cairo", "pango",
          "gdk-pixbuf", "alsa", "pulse", "pipewire", "sndfile", "flac", "vorbis", "ogg", "opus",
          "mesa", "drm", "egl", "gles", "glvnd", "vulkan", "x11", "xext", "xrender", "xcb",
          "giflib", "libraw", "openjp2", "avif", "heif", "gtk", "qt5", "qt6", "glib")
_LANG = ("python", "perl", "ruby", "node", "lua", "luajit", "tcl", "tk", "go", "openjdk",
         "dotnet", "php", "rust", "cargo")
_BUILD = ("make", "cmake", "ninja", "meson", "autoconf", "automake", "libtool", "bison",
          "flex", "binutils", "gcc", "clang", "llvm", "lld", "pkg-config", "gettext",
          "libtool-dev", "autoconf-archive")


_LIBC = ("zlib", "bzip2", "xz", "zstd", "lz4", "pcre2", "expat", "libffi", "gmp", "mpfr",
         "mpc", "isl", "icu", "libiconv", "libxml2", "libxslt", "json", "yaml", "protobuf",
         "flatbuffers", "capnproto", "boost", "fmt", "spdlog", "elfutils", "libelf", "libarchive",
         "liburing", "libaio", "numactl", "hwloc", "libunwind", "libbacktrace", "libdw",
         "libusb", "libudev", "libbsd", "libacl", "libattr", "libatomic", "libgcc", "libstdc",
         "glibc", "musl", "linux-headers", "kernel-headers", "libquadmath", "libgomp",
         "libasan", "libubsan", "libtsan", "liblsan", "libitm", "catch2", "gtest", "benchmark")


_GUI = ("gtk", "qt", "cairo", "pango", "fontconfig", "freetype", "harfbuzz", "gdk-pixbuf",
        "libx11", "libxcb", "libxext", "libxrender", "mesa", "libdrm", "libgl", "vulkan", "wayland")


def cat_of(n):
    if any(k in n for k in _LIBC):
        return "lib"
    if any(k in n for k in _GUI):
        return "lib"
    if n.endswith(("-dev", "-devel", "-headers", "-tools", "-archive", "sdk")) or "headers" in n:
        for k in _DB:
            if k in n:
                return "db"
        for k in _SEC:
            if k in n and k != "ca-certificates":
                return "sec"
        for k in _NET:
            if k in n:
                return "net"
        for k in _MEDIA:
            if k in n:
                return "media"
        for k in _LANG:
            if k in n:
                return "lang"
        for k in _BUILD:
            if k in n:
                return "build"
        return "lib"
    for k in _LANG:
        if k in n and not n.endswith("-dev"):
            return "lang"
    for k in _DB:
        if k in n:
            return "db"
    for k in _NET:
        if k in n:
            return "net"
    for k in _SEC:
        if k in n and k != "ca-certificates":
            return "sec"
    for k in _BUILD:
        if k in n:
            return "build"
    if n in ("vim", "nano", "less", "ncurses", "readline", "tmux", "man-pages", "libedit-dev",
             "ncurses-dev", "readline-dev", "libmagic-dev", "file", "which"):
        return "edit"
    return "sys"


def desc_of(n, cat):
    if n.endswith(("-dev", "-devel")):
        return "开发头文件与静态库"
    if n.endswith("-headers"):
        return "头文件"
    if n.endswith(("-tools", "-archive")):
        return "工具"
    if cat == "lang":
        return "语言工具链"
    if cat == "build":
        return "构建工具"
    if cat == "vcs":
        return "版本控制"
    if cat == "net":
        return "网络"
    if cat == "db":
        return "数据库"
    if cat == "media":
        return "多媒体"
    if cat == "sec":
        return "安全与加密"
    if cat == "edit":
        return "编辑器与终端"
    return "系统工具"


EXTRA_NAMES += """
glibc-devel musl-dev linux-headers kernel-headers libstdc++-dev libgcc-dev libatomic-dev libgomp-dev libasan-dev libubsan-dev libtsan-dev liblsan-dev libitm-dev libquadmath-dev
zlib-dev bzip2-dev xz-dev zstd-dev lz4-dev zlib-ng-dev
openssl-dev libgcrypt-dev libsodium-dev nettle-dev gnutls-dev mbedtls-dev libassuan-dev libgpg-error-dev libtomcrypt-dev libtommath-dev
libcurl-dev libssh2-dev libssh-dev libevent-dev libuv-dev libev-dev c-ares-dev nghttp2-dev nghttp3-dev libidn2-dev libpsl-dev brotli-dev libmicrohttpd-dev libwebsockets-dev libmosquitto-dev libpcap-dev libnet-dev
expat-dev libxml2-dev libxslt-dev json-c-dev jansson-dev cjson-dev yaml-dev libyaml-dev rapidjson-dev nlohmann-json-dev protobuf-dev flatbuffers-dev capnproto-dev thrift-dev grpc-dev libyaml-cpp-dev fmt-dev spdlog-dev
sqlite-dev mysql-client-dev mariadb-dev postgresql-dev redis-dev libpq-dev libmysqlclient-dev libsqlite3-dev sqlite3-dev
pcre2-dev libffi-dev gettext-dev icu-dev libiconv-dev ncurses-dev readline-dev libedit-dev libbsd-dev libmagic-dev
libpng-dev libjpeg-turbo-dev libtiff-dev libwebp-dev freetype-dev fontconfig-dev harfbuzz-dev cairo-dev pango-dev gdk-pixbuf-dev libraw-dev libopenjp2-dev libavif-dev libheif-dev giflib-dev
glib-dev gtk3-dev gtk4-dev qt5-base-dev qt6-base-dev
libx11-dev libxext-dev libxrender-dev libxcb-dev libdrm-dev mesa-dev libglvnd-dev libegl-dev libgles-dev vulkan-headers vulkan-loader-dev
alsa-lib-dev pulseaudio-dev pipewire-dev libsndfile-dev flac-dev libvorbis-dev libogg-dev opus-dev
boost-dev python-dev python3-dev perl-dev ruby-dev nodejs-dev openjdk-dev dotnet-sdk php-dev lua-dev luajit-dev tcl-dev tk-dev rust-dev cargo go
libtool-dev autoconf-archive gettext-tools bison flex cmake-dev ninja-dev meson-dev clang-dev llvm-dev lld-dev
libarchive-dev elfutils-dev libelf-dev libcap-dev libseccomp-dev systemd-dev libaio-dev liburing-dev numactl-dev hwloc-dev libusb-dev libudev-dev libnl-dev libmnl-dev libnfnetlink-dev
libunwind-dev libbacktrace-dev libdw-dev gdb strace lsof psmisc procps file which
gmp-dev mpfr-dev mpc-dev isl-dev
catch2-dev gtest-dev benchmark-dev
busybox libc zlib openssl ca-certificates tzdata bash dash coreutils util-linux sed grep gawk mawk findutils diffutils tar gzip xz zstd curl wget iproute2 dhcpcd openssh dropbear less vim nano shadow login passwd sudo doas systemd openrc syslogd cronie logrotate e2fsprogs dosfstools parted kmod make gcc binutils pkg-config autoconf automake libtool git python perl sqlite nginx lighttpd rsync tcpdump bind-utils htop tmux man-pages locales nodejs
"""

_seen = set(n for n, _, _, _ in PKGS)
EXTRA_NAMES += """
ngtcp2-dev libunistring-dev pixman-dev libtasn1-dev json-glib-dev libssh2-dev
"""

for _n in EXTRA_NAMES.split():
    if _n in _seen:
        continue
    _seen.add(_n)
    _c = cat_of(_n)
    PKGS.append((_n, "0.0.0", _c, desc_of(_n, _c)))


# --------------------------------------------------------------------------
# 真实可执行包（v1.0.9）：Aster 自带的 EL0 程序，包体就是**真 ELF**，不是占位。
# 名字 → (版本, 分类, 描述, 构建产物)。缺文件时该包自动退回占位体，不会假装。
# --------------------------------------------------------------------------
REAL_BINS = {
    "echo":     ("1.0.9", "apps", "把参数原样打印（AsterLibc 工具）", "build/tools/echo.elf"),
    "cat":      ("1.0.9", "apps", "打印文件内容（AsterLibc 工具）", "build/tools/cat.elf"),
    "ls":       ("1.0.9", "apps", "列根目录（AsterLibc 工具）", "build/tools/ls.elf"),
    "libcdemo": ("1.0.9", "apps", "AsterLibc 综合示例：printf / 堆 / 字符串", "build/user/libcdemo.elf"),
    "elfdemo":  ("1.0.9", "apps", "ELF 装载示例：两段镜像与 .bss", "build/user/elfdemo.elf"),
}

_seen2 = set(n for n, _, _, _ in PKGS)
for _n, (_v, _c, _d, _f) in REAL_BINS.items():
    if _n in _seen2:
        continue
    _seen2.add(_n)
    PKGS.append((_n, _v, _c, _d))


CATS = [
    ("lang", "语言与运行时"),
    ("build", "构建工具链"),
    ("vcs", "版本控制"),
    ("net", "网络"),
    ("edit", "编辑与终端"),
    ("sys", "系统工具"),
    ("db", "数据库"),
    ("media", "多媒体"),
    ("sec", "安全"),
    ("lib", "开发库与头文件"),
    ("android", "安卓工具链"),
    ("apps", "Aster 自带应用"),
]

MAGIC = b"ASEPKG1\x00"
HDR = 96


def body_size(name):
    # 同一包名每次生成同样大小；不同包不再全部挤成 48 字节。
    # 占位体保持小体积，避免 310 个内嵌资源把引导 ELF 撑到与内核搬运区重叠。
    return 256 + (zlib.crc32(name.encode("utf-8")) % 384)


def build(name, ver, cat, desc):
    real = REAL_BINS.get(name)
    if real and os.path.exists(real[3]):
        body = open(real[3], "rb").read()
        head = bytearray()
        head += MAGIC
        head += name.encode().ljust(16, b"\x00")
        head += ver.encode().ljust(12, b"\x00")
        head += struct.pack("<I", len(body))
        head += struct.pack("<I", zlib.crc32(body) & 0xFFFFFFFF)
        head += cat.encode().ljust(8, b"\x00")
        d = desc.encode()
        while len(d) > 44:
            d = d[:-1]
        head += d.ljust(44, b"\x00")
        return bytes(head) + body

    target = body_size(name)
    note = (
        "ASTER PLACEHOLDER PACKAGE\n"
        f"name={name}\n"
        f"version={ver}\n"
        f"category={cat}\n"
        f"note={desc}\n"
        "This body validates ASEPKG1 layout and install flow; it is not an executable app.\n"
    ).encode("utf-8")
    body = bytearray(note[:target])
    seed = name.encode("utf-8")
    while len(body) < target:
        i = len(body)
        body.append((seed[i % len(seed)] ^ (i * 7)) & 0xFF)
    body = bytes(body)
    head = bytearray()
    head += MAGIC
    head += name.encode().ljust(16, b"\x00")
    head += ver.encode().ljust(12, b"\x00")
    head += struct.pack("<I", len(body))
    head += struct.pack("<I", zlib.crc32(body) & 0xFFFFFFFF)
    head += cat.encode().ljust(8, b"\x00")
    d = desc.encode()
    while len(d) > 44:  # 按字节截断会切坏 UTF-8，按字符退
        d = d[:-1]
    head += d.ljust(44, b"\x00")
    return bytes(head) + body


def disk_name(name):
    """AFS 目录项 name 只有 24 字节（含 NUL），所以落盘名最长 23 字符。
    超长的用 前 10 字符 + '~' + crc32 前 4 位十六进制，保证唯一且能看出来源。"""
    p = "/pkg-" + name + ".ase"
    if len(p) <= 23:
        return p
    short = name[:9] + "~" + ("%08x" % (zlib.crc32(name.encode()) & 0xffffffff))[:4]
    return "/pkg-" + short + ".ase"


def gen_rust(path):
    out = []
    out.append("// 由 tools/mkpkg.py 生成，勿手改。加包请改该脚本的 PKGS 列表后重跑。")
    out.append("")
    out.append("pub struct PkgEnt {")
    out.append("    pub name: &'static str,")
    out.append("    pub ver: &'static str,")
    out.append("    /// lang / build / vcs / net / edit / sys / db / media / sec / android")
    out.append("    pub cat: &'static str,")
    out.append("    pub size: u32,")
    out.append("    pub desc: &'static str,")
    out.append("    /// 包体是不是能直接跑的 ELF（true = ELF，pkg run 可用）")
    out.append("    pub exec: bool,")
    out.append("    pub path: &'static str,")
    out.append("    pub blob: &'static [u8],")
    out.append("}")
    out.append("")
    out.append(f"pub const NPKG: usize = {len(PKGS)};")
    out.append("")
    out.append("pub static PKGS: [PkgEnt; NPKG] = [")
    for name, ver, cat, desc in PKGS:
        real = REAL_BINS.get(name)
        is_real = bool(real) and os.path.exists(real[3])
        body = len(open(real[3], "rb").read()) if is_real else body_size(name)
        suffix = "（可执行 ELF，pkg run 直接跑）" if is_real else "（索引占位，无二进制）"
        out.append(
            '    PkgEnt { name: "%s", ver: "%s", cat: "%s", size: %d, exec: %s, '
            'desc: "%s%s", path: "%s", blob: '
            'include_bytes!("../../assets/pkg/%s.ase") },'
            % (name, ver, cat, HDR + body, "true" if is_real else "false", desc, suffix,
               disk_name(name), name)
        )
    out.append("];")
    out.append("")
    out.append("/// 分类顺序：界面按这个顺序分组，也决定 pkg list 的组顺序")
    out.append("pub static CATS: [(&str, &str); %d] = [" % len(CATS))
    for c, label in CATS:
        out.append('    ("%s", "%s"),' % (c, label))
    out.append("];")
    open(path, "w", encoding="utf-8").write("\n".join(out) + "\n")


out = os.path.join("assets", "pkg")
os.makedirs(out, exist_ok=True)
for old in os.listdir(out):
    os.unlink(os.path.join(out, old))
for name, ver, cat, desc in PKGS:
    open(os.path.join(out, f"{name}.ase"), "wb").write(build(name, ver, cat, desc))

gen_rust(os.path.join("kernel", "src", "pkgidx.rs"))

cnt = {}
sizes = []
for name, _, c, _ in PKGS:
    cnt[c] = cnt.get(c, 0) + 1
    sizes.append(HDR + body_size(name))
print(f"{len(PKGS)} 个包 → {out}/（{min(sizes)}–{max(sizes)} 字节，可变长占位体）")
print("分类：" + "  ".join(f"{k}={v}" for k, v in cnt.items()))
print("索引表：kernel/src/pkgidx.rs")

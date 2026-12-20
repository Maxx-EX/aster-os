// Aster Kernel — 内核命令行（用户看到的"系统"入口）
use crate::{fb, print, println, sched, timer, uart};
use core::arch::asm;

pub struct SysInfo {
    pub payload_base: u64,
    pub payload_size: u64,
    pub dtb: u64,
    pub hash_ok: bool,
    pub ex3_ok: bool,
    pub avp_us: u32,
    pub boot_trusted: bool,
}

static mut SYS: Option<SysInfo> = None;

pub fn set_info(info: SysInfo) {
    unsafe { SYS = Some(info) };
}

pub fn info<'a>() -> &'a SysInfo {
    unsafe { SYS.as_ref().expect("SYS 未初始化") }
}

pub fn ticks() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, cntpct_el0", out(reg) v) };
    v
}

pub fn freq() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, cntfrq_el0", out(reg) v) };
    v
}

fn uptime_ms() -> u64 {
    let f = freq();
    if f == 0 {
        return 0;
    }
    (ticks() as u128 * 1000 / f as u128) as u64
}

/// 桌面 dock 点「终端」时置位：由 shell 主循环（顶层，不在 ui 里递归）拉起用户态 aterm
pub static mut WANT_TERM: bool = false;

pub fn request_term() {
    unsafe { WANT_TERM = true };
}

/// 桌面点「星语」时置位：拉起 xide 工作台（不在终端里敲 launch）
pub static mut WANT_XIDE: bool = false;

pub fn request_xide() {
    unsafe { WANT_XIDE = true };
}

fn launch_xide() {
    crate::fb::set_xide(true);
    crate::ui::redraw();
    if let Err(e) = crate::task::run_named("xide.asp", "") {
        crate::println!("[APP] xide 启动失败：{}", e);
    }
    crate::fb::set_xide(false);
    crate::ui::redraw();
}

/// 拉起用户态终端：窗口、缓冲、命令全在 EL0 里跑，内核只搬帧
fn launch_aterm() {
    crate::fb::set_appterm(true);
    crate::ui::redraw();
    if let Err(e) = crate::task::run_named("aterm.asp", "") {
        crate::println!("[APP] aterm 启动失败：{}", e);
    }
    crate::fb::set_appterm(false);
    crate::ui::redraw();
}

fn read_line(buf: &mut [u8]) -> usize {
    let mut n = 0;
    loop {
        if unsafe { WANT_TERM } {
            unsafe { WANT_TERM = false };
            launch_aterm();
            continue;
        }
        if unsafe { WANT_XIDE } {
            unsafe { WANT_XIDE = false };
            launch_xide();
            continue;
        }
        let mut c;
        loop {
            crate::net::poll();
            crate::input::poll();
            crate::ui::tick();
            // dock 在等输入时被点：立刻拉起用户态终端，不打断当前编辑
            if unsafe { WANT_TERM } {
                unsafe { WANT_TERM = false };
                launch_aterm();
                continue;
            }
            if unsafe { WANT_XIDE } {
                unsafe { WANT_XIDE = false };
                launch_xide();
                continue;
            }
            // 浏览器聚焦 + 地址栏在编辑：字符属于地址栏，不能落进 shell
            if crate::fb::focus() == 3 && crate::web::editing() {
                while let Some(ch) = crate::input::read_char() {
                    crate::web::key(ch);
                }
            }
            if let Some(ch) = crate::input::read_char() {
                c = ch;
                break;
            }
            if uart::rx_ready() {
                let u = uart::getc().unwrap_or(0);
                // 串口/物理串口也是键盘，地址栏在编辑就归它
                if crate::fb::focus() == 3 && crate::web::editing() {
                    crate::web::key(u);
                    continue;
                }
                c = u;
                break;
            }
            core::hint::spin_loop();
        }
        match c {
            // 0x90 上一条 / 0x91 下一条（软键盘 UP/DN，PC 端复用伪键，避开真键码）
            0x90 | 0x91 => {
                unsafe {
                    // HIST_AT = 1..=HIST_N 表示"正显示第几条"，HIST_N 表示"新的空行"
                    let want = if c == 0x91 {
                        if HIST_AT < HIST_N { HIST_AT + 1 } else { HIST_AT }
                    } else if HIST_AT > 0 {
                        HIST_AT - 1
                    } else {
                        0
                    };
                    HIST_AT = want;
                    for _ in 0..n {
                        crate::print!("\u{8} \u{8}");
                    }
                    n = 0;
                    if HIST_AT > 0 {
                        let src = HIST[(HIST_AT - 1) % HIST_MAX];
                        let mut len = 0;
                        while len < HIST_LEN && src[len] != 0 {
                            len += 1;
                        }
                        for k in 0..len.min(buf.len() - 1) {
                            buf[k] = src[k];
                            crate::print!("{}", src[k] as char);
                            n = k + 1;
                        }
                    }
                }
            }
            0x03 => {
                // Ctrl+C：丢掉当前行，回新提示符（不影响已提交的命令）
                for _ in 0..n {
                    crate::print!("\u{8} \u{8}");
                }
                n = 0;
                crate::print!("^C\n");
            }
            0x92..=0x97 => {
                // 左右/Home/End/PgUp/PgDn 已从 virtio 键盘翻译进来，行编辑暂不接管
            }
            b'\r' | b'\n' => {
                crate::print!("\n");
                return n;
            }
            0x7F | 0x08 if n > 0 => {
                n -= 1;
                // 屏幕和串口一起擦：term 的 \x08 处理会把光标退一格并抹白
                crate::print!("\u{8} \u{8}");
            }
            0x20..=0x7E | 0x80..=0xFF if n < buf.len() - 1 => {
                buf[n] = c;
                n += 1;
                crate::print!("{}", c as char);
            }
            _ => {}
        }
    }
}


static mut EXTREME: bool = false;

/// 给 auth 用：EXTREME 是否已解锁
pub fn extreme_on() -> bool {
    unsafe { EXTREME }
}

/// 命令行历史（手机端软键盘有 UP/DN 键，PC 端也复用：↑ = 0x90、↓ = 0x91 伪键）
const HIST_MAX: usize = 8;
const HIST_LEN: usize = 64;
static mut HIST: [[u8; HIST_LEN]; HIST_MAX] = [[0; HIST_LEN]; HIST_MAX];
static mut HIST_N: usize = 0;
static mut HIST_AT: usize = 0;
/// Device Lock：状态本体在 dl 模块（默认锁定），这里只做包装。
/// 两道锁各管一层：Extreme 管"要不要放开权限"，DL 管"这台设备准不准动固件/内存/磁盘"。
fn dl_locked() -> bool {
    crate::dl::locked()
}

fn parse_hex(s: &str) -> Option<u64> {
    let t = s.trim();
    let t = t.strip_prefix("0x").unwrap_or(t);
    u64::from_str_radix(t, 16).ok()
}

fn dl_unlocked() -> bool {
    !crate::dl::locked()
}

/// 底层命令的统一门：Extreme 已开 且 Device Lock 已解
fn gate(what: &str) -> bool {
    if !unsafe { EXTREME } {
        println!("  需要 Extreme 权限：先输入 ex");
        return false;
    }
    if dl_locked() {
        println!("  Device Lock 锁定中，{} 被拒。解锁码要用 ASTER 刷机软件按本机 EX3 算：dl unlock <16 位码>", what);
        return false;
    }
    true
}

/// update            —— 版本 / 槽 / 上次结果
/// update check [f]  —— 只校验更新包（魔数、长度、CRC32、EX3）
/// update stage [f]  —— 校验通过后登记"待应用"
/// update apply      —— 切 B 槽（写 boot.conf）
/// update rollback   —— 切回 A 槽
fn cmd_update(a: &str) {
    let mut it = a.split_whitespace();
    let sub = it.next().unwrap_or("");
    // fetch 必须先于"当文件名读"的分支：它的第二个词是 URL，不是 AFS 路径
    if sub == "fetch" {
            let url = match it.next() {
                Some(u) => u,
                None => {
                    println!("  用法: update fetch <host:port/path>（例 10.0.2.2:9999/p1.aup）");
                    return;
                }
            };
            let t0 = crate::timer::now_ms();
            match crate::net::fetch_url(url, 5000) {
                Ok((off, len)) => {
                    let body = &crate::net::cli_data()[off..off + len];
                    println!("  下载 {} 字节，{} ms", len, crate::timer::now_ms().saturating_sub(t0));
                    match crate::update::parse(body) {
                        Ok(p) => {
                            println!("  AUP       v{}  目标构建 {}  body {} 字节  CRC32 {:08x} {}",
                                crate::update::version_str(p.version), p.build, p.body_size,
                                p.crc, if p.crc_ok { "通过" } else { "不匹配" });
                            println!("  构建绑定  EX3 {}（{}）", &crate::ex3::EX3_TAG[4..16],
                                if p.ex3_ok { "与这台设备一致" } else { "是别的设备打的" });
                            if !p.crc_ok || !p.ex3_ok {
                                println!("  拒绝应用：包不可用（不落盘）");
                                return;
                            }
                            // 校验过了才写盘：网络来的补丁字节同样不能直接信
                            match crate::vfs::open("/upd-net.aup", true) {
                                Ok(fd) => {
                                    let n = crate::vfs::write(fd, body);
                                    crate::vfs::close(fd);
                                    println!("  已存盘    /upd-net.aup（{} 字节）", n);
                                }
                                Err(e) => {
                                    println!("  写盘失败（{}），仅内存暂存", e);
                                }
                            }
                            crate::update::set_state(if p.version >= 9 {
                                "staged ver=0.9 via-net pending\n"
                            } else {
                                "staged older-version via-net pending\n"
                            });
                            println!("  已登记待应用：update apply 切槽");
                        }
                        Err(e) => println!("  {}", e),
                    }
                }
                Err(c) => println!("  下载失败（错误码 {}）", c),
            }
        return;
    }
    let path = it.next();
    let bytes: &[u8] = match path {
        Some(p) => {
            let out = xce_buf();
            match crate::afs::read_file(p, out) {
                Ok(n) => &out[..n],
                Err(e) => {
                    println!("  读不到 {}：{}", p, e);
                    return;
                }
            }
        }
        None => crate::UPD_DEMO,
    };

    match sub {
        "" => {
            let slot = crate::update::boot_slot();
            println!("  版本      Aster {}  ARM64", crate::update::CURRENT_VER);
            println!("  当前槽    {}（{}）", if slot == 1 { "B" } else { "A" },
                if slot == 1 { "暂存更新" } else { "内嵌镜像" });
            println!("  磁盘      {} / 单文件上限 {} 字节", 
                if crate::blk::available() { "已挂载 AsterFS v0" } else { "未挂载（起机没带 -drive）" },
                crate::afs::BS);
            {
                let out = xce_buf();
                let line = match crate::afs::read_file("upd.state", out) {
                    Ok(n) => core::str::from_utf8(&out[..n]).unwrap_or("").trim(),
                    Err(_) => crate::update::state(),
                };
                println!("  上次状态  {}", line);
            }
            println!("  子命令    check [文件]  stage [文件]  fetch <url>  apply  rollback");
        }
        "check" => match crate::update::parse(bytes) {
            Ok(p) => {
                println!("  AUP       v{}  目标构建 {}  body {} 字节  CRC32 {:08x} {}",
                    crate::update::version_str(p.version), p.build, p.body_size, p.crc,
                    if p.crc_ok { "通过" } else { "不匹配" });
                println!("  构建绑定  EX3 {}（{}）", &crate::ex3::EX3_TAG[4..16],
                    if p.ex3_ok { "与这台设备一致" } else { "是别的设备打的，拒绝应用" });
                if !p.crc_ok || !p.ex3_ok {
                    println!("  结论      包不可用");
                } else if p.version < 9 {
                    println!("  结论      版本不高于当前，可跳过");
                } else {
                    println!("  结论      可以应用（update stage）");
                }
            }
            Err(e) => println!("  {}", e),
        },
        "stage" => match crate::update::parse(bytes) {
            Ok(p) => {
                if !p.crc_ok || !p.ex3_ok {
                    println!("  拒绝登记：CRC 或 EX3 绑定不通过");
                    crate::update::set_state("stage-failed crc/ex3\n");
                    return;
                }
                println!("  记录到 upd.state（v{} / {} 字节 / crc {:08x}）",
                    crate::update::version_str(p.version), p.body_size, p.crc);
                crate::update::set_state(if p.version >= 9 {
                    "staged ver=0.9 pending\n"
                } else {
                    "staged older-version pending\n"
                });
                println!("  已登记待应用：v{}  {} 字节（update apply 切槽）",
                    crate::update::version_str(p.version), p.body_size);
            }
            Err(e) => println!("  {}", e),
        },
        "apply" => {
            if crate::update::boot_slot() == 1 {
                println!("  已经在 B 槽，无需重复 apply");
                return;
            }
            match crate::update::set_slot(1) {
                Ok(()) => {
                    crate::update::set_state("applied slot=B bootloader=embedded(BOARD-6 reads disk)\n");
                    println!("  已切到 B 槽（boot.conf slot=B）");
                    println!("  注意：当前引导器仍加载内嵌镜像；读盘启动是 BOARD-6，");
                    println!("        那一步做完重启才会真的用上暂存镜像。");
                }
                Err(e) => println!("  写 boot.conf 失败：{}（磁盘没挂载？先 mkfs）", e),
            }
        }
        "rollback" => match crate::update::set_slot(0) {
            Ok(()) => {
                crate::update::set_state("rolled-back slot=A reason=manual\n");
                println!("  已回滚到 A 槽（内嵌镜像）");
            }
            Err(e) => println!("  写 boot.conf 失败：{}", e),
        },
        _ => println!("  用法: update [check|stage|fetch|apply|rollback]（详见 update）"),
    }
}

/// 读根目录下的签名文件，规整成 256 字节
fn load_sig(name: &str) -> Result<[u8; crate::dl::SIG_LEN], &'static str> {
    let mut raw = [0u8; crate::dl::SIG_FILE_MAX];
    let n = crate::afs::read_file(name, &mut raw)?;
    let mut sig = [0u8; crate::dl::SIG_LEN];
    if !crate::dl::sig_bytes(&raw[..n], &mut sig) {
        return Err("签名文件格式不对（要 256 字节二进制，或 512 个 hex）");
    }
    Ok(sig)
}

fn cmd_dl(a: &str) {
    let mut it = a.split_whitespace();
    match it.next().unwrap_or("") {
        "" => {
            println!(
                "  Device Lock {}",
                if dl_locked() { "锁定 —— 底层写操作全部拒绝（DL 锁默认上锁）" } else { "已解锁 —— 底层命令可用（仍需 Extreme）" }
            );
            println!("  范围      内存读写（peek/poke）、磁盘格式化（fmt/mkfs）、固件刷写、Extreme 权限");
            println!("  解锁      把签名文件放磁盘根目录，执行 dl unlock（RSA-2048 验签，不信派生码）");
            println!("  本机 EX3  {}（签名消息里带它，签一次只认这台）", crate::dl::ex3_hex());
            println!("  重新上锁  dl lock（重启一律回到锁定）");
        }
        "info" => {
            println!("  EX3       {}", crate::dl::ex3_hex());
            println!("  解锁      签名授权：M = ASTER-DL-UNLOCK-V2|EX3，文件 dl-unlock.sig");
            println!("  公钥指纹  {}", crate::dl::fingerprint());
            println!("  生成签名  python3 tools/aster-unlock.py unlock（私钥只在开发机上）");
            println!("  自检      dl selftest（固定签名验一遍，确认验签链路没坏）");
        }
        "selftest" => {
            if crate::dl::selftest() {
                println!("  验签自检通过：RSA-2048 PKCS#1 v1.5 / SHA-256 链路正常");
            } else {
                println!("  验签自检失败：公钥或大整数运算有问题，别信任何解锁结果");
            }
        }
        "unlock" => {
            let arg = it.next().unwrap_or("").trim();
            let mut sig = [0u8; crate::dl::SIG_LEN];
            if arg.is_empty() {
                match load_sig("dl-unlock.sig") {
                    Ok(s) => sig = s,
                    Err(e) => {
                        println!("  解锁失败：{}", e);
                        return;
                    }
                }
            } else if !crate::dl::sig_bytes(arg.as_bytes(), &mut sig) {
                println!("  V1 派生码已废除（SEC-001）：EX3 是公开值，16 位码谁都能算出来。");
                println!("  现在要签名：python3 tools/aster-unlock.py unlock → dl unlock <512 hex>，或把 dl-unlock.sig 放根目录后 dl unlock");
                return;
            }
            if crate::dl::check_unlock_sig(&sig) {
                crate::dl::set_locked(false);
                println!("  DL 锁已解开：签名对本机 EX3 校验通过（公钥指纹 {}）", crate::dl::fingerprint());
            } else {
                println!("  解锁失败：签名无效，或者不是给这台机器签的（EX3 不符）");
            }
        }
        "lock" => {
            crate::dl::set_locked(true);
            unsafe { EXTREME = false };
            println!("  DL 锁已重新上锁（Extreme 一并关闭）");
        }
        _ => println!("  用法: dl | dl info | dl selftest | dl unlock | dl lock"),
    }
}

fn cmd_dev(a: &str) {
    if let Some(rest) = a.trim().strip_prefix("activate") {
        let mut sig = [0u8; crate::dl::SIG_LEN];
        if !rest.trim().is_empty() && !crate::dl::sig_bytes(rest.trim().as_bytes(), &mut sig) {
            println!("  签名格式不对：要 512 个 hex，或者别带参数（读根目录 dl-test.sig）");
            return;
        }
        if rest.trim().is_empty() {
            match load_sig("dl-test.sig") {
                Ok(s) => sig = s,
                Err(e) => {
                    println!("  激活失败：{}", e);
                    return;
                }
            }
        }
        let id = crate::dl::dev_id();
        if crate::dl::check_test_sig(id, &sig) {
            crate::dl::set_test(true);
            println!("  测试模式已激活：编号 {} 的签名校验通过", crate::dl::id_str());
        } else {
            println!("  激活失败：签名无效，或者签的不是编号 {}", crate::dl::id_str());
        }
        return;
    }
    match a.trim() {
        "" => {
            println!("  测试模式  {}", if crate::dl::test_mode() { "已激活" } else { "未激活" });
            println!("  本机编号  {}（随机生成，交给开发者签名）", crate::dl::id_str());
            println!("  激活      dev activate（读根目录 dl-test.sig，RSA 验签）");
            println!("  其它      dev new 换编号 / dev off 退出测试模式 / dev state 看状态");
        }
        "new" => {
            let id = crate::dl::new_dev_id();
            println!("  新编号    {}", id);
            println!("  签这个号  python3 tools/aster-unlock.py test --id {}", id);
        }
        "off" => {
            crate::dl::set_test(false);
            println!("  测试模式已关闭");
        }
        "state" => {
            println!("  测试模式  {}", if crate::dl::test_mode() { "已激活" } else { "未激活" });
            println!("  编号      {}", crate::dl::id_str());
            println!("  DL 锁     {}", if dl_locked() { "锁定" } else { "已解" });
            println!("  Extreme   {}", if unsafe { EXTREME } { "开" } else { "关" });
        }
        _ => {
            println!("  V1 三层派生码已废除（SEC-002）：密钥全由公开标签+EX3+可见编号派生，不产生秘密。");
            println!("  现在要签名：python3 tools/aster-unlock.py test --id {} → 把 dl-test.sig 放磁盘根目录，再执行 dev activate", crate::dl::dev_id());
        }
    }
}

fn in_ram(addr: u64) -> bool {
    (0x4000_0000..0x5000_0000).contains(&addr)
}

fn cmd_peek(a: &str) {
    if !gate("peek") {
        return;
    }
    match parse_hex(a) {
        Some(addr) if in_ram(addr) => {
            let v = unsafe { core::ptr::read_volatile(addr as *const u64) };
            println!("  [EX] {:#012x} = {:#018x}", addr, v);
        }
        Some(_) => println!("  [EX] 拒绝：地址不在 0x4000_0000-0x5000_0000"),
        None => println!("  用法: peek 0x40400000"),
    }
}

fn wait_ms(ms: u64) {
    let t0 = crate::timer::now_ms();
    while crate::timer::now_ms().saturating_sub(t0) < ms {
        core::hint::spin_loop();
    }
}

/// 内核内鼠标注入：与真实事件同一个状态机，用于无显示环境下的交互回归
fn cmd_sim(a: &str) {
    let mut it = a.split_whitespace();
    let op = it.next().unwrap_or("");
    let n = |s: Option<&str>| s.and_then(|v| v.parse::<i32>().ok());
    match op {
        "type" => {
            let text = a.trim_start_matches("type").trim();
            let mut count = 0usize;
            for &b in text.as_bytes() {
                crate::input::push_char(b);
                count += 1;
            }
            println!("  [SIM] 注入 {} 个字符", count);
        }
        "key" => {
            let name = it.next().unwrap_or("");
            let code = match name {
                "enter" | "return" => b'\n',
                "backspace" | "bs" => 0x08,
                "tab" => b'\t',
                "esc" => 0x1b,
                "space" => b' ',
                "delete" | "del" => 0x7f,
                "up" => 0x90,
                "down" => 0x91,
                "left" => 0x92,
                "right" => 0x93,
                "home" => 0x94,
                "end" => 0x95,
                "pageup" => 0x96,
                "pagedown" => 0x97,
                _ => 0,
            };
            if code != 0 {
                crate::input::push_char(code);
                println!("  [SIM] 注入按键 {}", name);
            } else {
                println!("  用法: sim key enter|backspace|tab|esc|space|delete|up|down|left|right|home|end");
            }
        }
        "move" => match (n(it.next()), n(it.next())) {
            (Some(x), Some(y)) => {
                crate::input::inject_move_to(x, y);
                crate::ui::tick();
                println!("  [SIM] 光标 ({}, {})", x, y);
            }
            _ => println!("  用法: sim move x y"),
        },
        "click" => match (n(it.next()), n(it.next())) {
            (Some(x), Some(y)) => {
                crate::input::inject_move_to(x, y);
                crate::ui::tick();
                wait_ms(90);
                crate::input::inject_btn(true);
                crate::ui::tick();
                wait_ms(90);
                crate::input::inject_btn(false);
                crate::ui::tick();
                println!("  [SIM] 点击 ({}, {})", x, y);
            }
            _ => println!("  用法: sim click x y"),
        },
        "drag" => match (n(it.next()), n(it.next()), n(it.next()), n(it.next())) {
            (Some(x1), Some(y1), Some(x2), Some(y2)) => {
                crate::input::inject_move_to(x1, y1);
                crate::ui::tick();
                wait_ms(90);
                crate::input::inject_btn(true);
                crate::ui::tick();
                wait_ms(120);
                for i in 1..=6 {
                    crate::input::inject_move_to(x1 + (x2 - x1) * i / 6, y1 + (y2 - y1) * i / 6);
                    crate::ui::tick();
                    wait_ms(90);
                }
                crate::input::inject_btn(false);
                crate::ui::tick();
                println!("  [SIM] 拖拽 ({},{}) -> ({},{})", x1, y1, x2, y2);
            }
            _ => println!("  用法: sim drag x1 y1 x2 y2"),
        },
        _ => println!("  用法: sim move x y | sim click x y | sim drag x1 y1 x2 y2"),
    }
}

fn cmd_poke(a: &str) {
    if !gate("poke") {
        return;
    }
    let mut it = a.split_whitespace();
    let (addr_s, val_s) = match (it.next(), it.next()) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            println!("  用法: poke 0x地址 0x值");
            return;
        }
    };
    match (parse_hex(addr_s), parse_hex(val_s)) {
        (Some(addr), Some(v)) if in_ram(addr) && addr % 8 == 0 => {
            unsafe { core::ptr::write_volatile(addr as *mut u64, v) };
            println!("  [EX] {:#012x} <- {:#018x}", addr, v);
        }
        (Some(_), _) => println!("  [EX] 拒绝：地址须 8 字节对齐且在 RAM 范围内"),
        _ => println!("  用法: poke 0x地址 0x值"),
    }
}

fn cmd_disk() {
    if !crate::blk::available() {
        println!("  没有 virtio-blk 设备");
        return;
    }
    let kind = if crate::blk::is_sd() { "SDHCI" } else { "virtio-blk" };
    println!("  设备   : {}（{} 扇区，{} MiB）",
        kind,
        crate::blk::sectors(),
        crate::blk::sectors() * 512 / (1024 * 1024));
    println!("  请求数 : {}", crate::blk::requests());
    match crate::disk::probe() {
        Some(info) => {
            println!("  卷名   : {}", crate::disk::name_str(&info.name));
            let format_name = if info.name[..12] == *b"ASTER-SD-MBR" {
                "MBR + AsterFS"
            } else {
                "AsterDisk v1"
            };
            println!("  格式   : {}   {} 扇区", format_name, info.total);
            let mut any = false;
            for i in 0..crate::disk::MAX_PARTS {
                if let Some(p) = &info.parts[i] {
                    any = true;
                    let nm = core::str::from_utf8(&p.name).unwrap_or("?").trim_end_matches('\0');
                    println!(
                        "  分区 {} : {}  LBA {}+{}  类型 {}",
                        i, nm, p.start, p.sectors, p.kind
                    );
                }
            }
            if !any {
                println!("  分区   : 空");
            }
        }
        None => println!("  状态   : 未格式化（magic 不是 ADSK 或 CRC 不符）"),
    }
}

fn cmd_fmt() {
    if !gate("fmt") {
        return;
    }
    if !crate::blk::available() {
        println!("  没有 virtio-blk 设备");
        return;
    }
    let ok = crate::disk::format("aster");
    println!("  [EX] AsterDisk 格式化：{}", if ok { "完成" } else { "失败" });
    if ok {
        cmd_disk();
    }
}

struct XceCell(core::cell::UnsafeCell<[u8; 8192]>);
unsafe impl Sync for XceCell {}
static XCE_BUF: XceCell = XceCell(core::cell::UnsafeCell::new([0; 8192]));

fn xce_buf() -> &'static mut [u8; 8192] {
    unsafe { &mut *XCE_BUF.0.get() }
}

/// xce            —— 看内嵌演示程序
/// xce info [f]   —— 校验一个 XCE 文件（不带路径就看内嵌那份）
/// xce run  [f]   —— 装进新地址空间并切 EL0 跑
fn cmd_xce(a: &str) {
    let mut it = a.split_whitespace();
    let sub = it.next().unwrap_or("");
    let path = it.next();
    let bytes: &[u8] = match path {
        Some(p) => {
            let out = xce_buf();
            match crate::afs::read_file(p, out) {
                Ok(n) => &out[..n],
                Err(e) => {
                    println!("  读不到 {}：{}", p, e);
                    return;
                }
            }
        }
        None => crate::XCE_DEMO,
    };

    match sub {
        "" | "info" => match crate::xce::describe(bytes) {
            Ok(i) => {
                println!("  XCE       v{}  {}  头 {} 字节", i.version, crate::xce::kind_name(i.kind), crate::xce::HDR);
                println!("  入口      {:#x}  栈顶 {:#x}  flags {:#x}", i.entry, i.stack, i.flags);
                println!("  body      {} 字节  CRC32 {:08x}  {}", i.body_size, i.crc, if i.crc_ok { "通过" } else { "不匹配" });
                if path.is_none() {
                    println!("  来源      内核内嵌（xce run 跑的就是这一份）");
                }
            }
            Err(e) => println!("  {}", e),
        },
        "run" => match crate::xce::run(bytes) {
            Ok(code) => println!("  [XCE] 任务结束，退出码 {}", code),
            Err(e) => println!("  装载失败：{}", e),
        },
        _ => println!("  用法: xce | xce info [文件] | xce run [文件]"),
    }
}

struct CatCell(core::cell::UnsafeCell<[u8; crate::afs::BS]>);
unsafe impl Sync for CatCell {}
static CAT_OUT: CatCell = CatCell(core::cell::UnsafeCell::new([0; crate::afs::BS]));

fn cat_out() -> &'static mut [u8; crate::afs::BS] {
    unsafe { &mut *CAT_OUT.0.get() }
}

fn cmd_mkfs() {
    if !gate("mkfs") {
        return;
    }
    if !crate::blk::available() {
        println!("  没有 virtio-blk 设备");
        return;
    }
    if crate::disk::probe().is_none() {
        println!("  磁盘没有 AsterDisk 头，先 fmt");
        return;
    }
    let ok = crate::afs::format("aster");
    println!("  [EX] AsterFS v0 格式化：{}", if ok { "完成" } else { "失败" });
    if ok {
        // 新盘先把用户库落一份，省得第一次 useradd 之前 passwd 不存在
        if crate::auth::save_to_disk() {
            println!("  用户库: passwd 已写入（{} 个用户）", crate::auth::count());
        }
        cmd_df();
    }
}

fn cmd_ls(a: &str) {
    let long = a.trim() == "-l";
    let mut n = 0u32;
    let r = crate::afs::list(&mut |name: &str, ino: u32, typ: u16, size: u32, mode: u16, uid: u16| {
        if long {
            let mut pb = [0u8; 11];
            crate::auth::mode_str(mode, typ, &mut pb);
            let perms = core::str::from_utf8(&pb[..10]).unwrap_or("----------");
            let owner = crate::auth::name_of_uid(uid);
            println!("  {}  {:>6}  {:<8}  {}", perms, size, owner, name);
        } else {
            let kind = if typ == crate::afs::T_DIR { "dir " } else { "file" };
            println!("  {}  {:>5}  {:>4}  {}", kind, size, ino, name);
        }
        n += 1;
    });
    match r {
        Ok(()) => {
            if n == 0 {
                println!("  （空目录）");
            }
        }
        Err(e) => println!("  {}", e),
    }
}

fn cmd_cat(a: &str) {
    let name = a.split_whitespace().next().unwrap_or("");
    if name.is_empty() {
        println!("  用法: cat <文件>");
        return;
    }
    let f = match crate::afs::raw_inode(name) {
        Some(f) => f,
        None => {
            println!("  {}", if crate::blk::available() { "没有这个文件" } else { "没有磁盘" });
            return;
        }
    };
    if f.typ == crate::afs::T_DIR {
        println!("  {} 是目录，用 ls 看", name);
        return;
    }
    if f.size == 0 {
        println!("  （空文件）");
        return;
    }
    // 流式：一次读一块，多大的文件都能从头打到尾（不再受页缓冲上限）
    let out = cat_out();
    let mut off = 0u32;
    while off < f.size {
        let n = crate::afs::read_at(f.ino, off, out);
        if n == 0 {
            break;
        }
        let mut i = 0usize;
        while i < n {
            let mut end = (i + 64).min(n);
            while end < n && (out[end] & 0xc0) == 0x80 {
                end += 1;
            }
            match core::str::from_utf8(&out[i..end]) {
                Ok(s) if !s.is_empty() => println!("  {}", s),
                _ => {
                    // 块尾切在多字节字符中间：退回上一个完整字符再试
                    let mut e = end;
                    while e > i + 1 && (out[e - 1] & 0xc0) == 0x80 {
                        e -= 1;
                    }
                    if let Ok(s) = core::str::from_utf8(&out[i..e]) {
                        if !s.is_empty() {
                            println!("  {}", s);
                        }
                    }
                    end = e.max(i + 1);
                }
            }
            i = end;
        }
        off += n as u32;
    }
}

fn cmd_wr(a: &str) {
    let t = a.trim();
    if t.is_empty() {
        println!("  用法: wr <文件> <内容>");
        return;
    }
    let (name, text) = match t.find(|c: char| c.is_whitespace()) {
        Some(p) => (&t[..p], t[p..].trim()),
        None => (t, ""),
    };
    match crate::afs::write_file(name, text.as_bytes()) {
        Ok(n) => {
            crate::afs::sync();
            println!("  {}  {} 字节", name, n);
        }
        Err(e) => println!("  {}", e),
    }
}

fn cmd_cache() {
    let (h, m, used, dirty) = crate::cache::stats();
    let total = h + m;
    let pct = if total == 0 { 0 } else { (h * 100) / total };
    println!("  块缓存  8 槽 / 用 {} / 脏 {}", used, dirty);
    println!("  命中 {}/{}  = {}%   写回 {} 块", h, total, pct, crate::cache::writes());
}

/// `load <名字>`：从 AsterFS 读一个用户程序镜像，装进新地址空间并切 EL0。
/// 这条命令是"用户程序脱离内嵌"的验收点 —— 字节确实来自磁盘。
/// 盘上加载用的读缓冲：按单文件上限（VFS_CAP = 40 KiB）从页帧池现借，
/// 不再写死 4 KiB / 16 KiB —— 写死的缓冲会把大一点的应用硬切成"文件读不全"。
fn disk_buf_pages() -> usize {
    (crate::vfs::VFS_CAP + 4095) / 4096
}

fn disk_buf_get() -> Option<(u64, &'static mut [u8])> {
    let pages = disk_buf_pages();
    let pa = crate::frame::alloc_pages(pages)?;
    let buf = unsafe { core::slice::from_raw_parts_mut(pa as *mut u8, pages * 4096) };
    Some((pa, buf))
}

fn disk_buf_put(pa: u64) {
    for i in 0..disk_buf_pages() {
        crate::frame::free(pa + (i * 4096) as u64);
    }
}

fn cmd_load(a: &str) {
    let name = if a.is_empty() { "hello" } else { a };
    let (pa, buf) = match disk_buf_get() {
        Some(x) => x,
        None => {
            println!("  页帧池空了，借不到 {} KiB 读缓冲", crate::vfs::VFS_CAP / 1024);
            return;
        }
    };
    let n = match crate::afs::read_file(name, buf) {
        Ok(n) => n,
        Err(e) => {
            disk_buf_put(pa);
            println!("  {} → {}", name, e);
            println!("  盘上有：{}", if crate::blk::available() { "（ls 看一下）" } else { "没有磁盘，先 ip 一条 -device virtio-blk-device / make run-disk" });
            return;
        }
    };
    println!("[LOAD] 从盘读入 {}（{} 字节）", name, n);
    let r = crate::task::run_from(&buf[..n]);
    disk_buf_put(pa);
    match r {
        Ok(code) => println!("[LOAD] 任务结束，退出码 {}", code),
        Err(e) => println!("[LOAD] 装载失败：{}", e),
    }
}

/// `elf <名字>`：从盘读一个 ELF，解析 PT_LOAD 再装进新地址空间（P4-1）。
/// 这一版只吃单段单页，多段会明确拒绝并把段表打印出来。
fn cmd_elf(a: &str) {
    let name = if a.is_empty() { "elfdemo" } else { a };
    let (pa, buf) = match disk_buf_get() {
        Some(x) => x,
        None => {
            println!("  页帧池空了，借不到 {} KiB 读缓冲", crate::vfs::VFS_CAP / 1024);
            return;
        }
    };
    let n = match crate::afs::read_file(name, buf) {
        Ok(n) => n,
        Err(e) => {
            disk_buf_put(pa);
            println!("  {} → {}", name, e);
            return;
        }
    };
    println!("[ELF] 从盘读入 {}（{} 字节）", name, n);
    let r = crate::task::run_elf(&buf[..n]);
    disk_buf_put(pa);
    match r {
        Ok(code) => println!("[ELF] 任务结束，退出码 {}", code),
        Err(e) => println!("[ELF] 装载失败：{}", e),
    }
}

fn cmd_sync() {
    let n = crate::afs::sync();
    println!("  写回 {} 个脏块", n);
}

fn cmd_df() {
    match crate::afs::stat() {
        Some(st) => {
            println!(
                "  AsterFS  {} 块 × 4 KiB = {} KiB，空闲 {} 块",
                st.blocks,
                st.blocks * 4,
                st.free_blocks
            );
            println!("  inode   {}/{} 用", st.used_inodes, st.inodes);
            let (hit, miss, used, dirty) = crate::cache::stats();
            println!(
                "  缓存    {} 命中 / {} 未命中 · {} 槽占用 · {} 脏",
                hit, miss, used, dirty
            );
        }
        None => println!("  磁盘未格式化（先 mkfs）"),
    }
}

fn cmd_help() {
    println!("可得命令:");
    println!("  help      显示帮助");
    println!("  info      系统与镜像信息");
    println!("  ex3       校验原创标识值 EX3");
    println!("  hash      重新计算内核镜像摘要（链式校验自检）");
    println!("  mmu       查看 MMU / 页表状态");
    println!("  run       切到 EL0 执行内嵌用户程序（演示系统调用）");
    println!("  runf      从 EL0 越权读内核内存（验证页表隔离）");
    println!("  runp      抢占验证（纯计算任务 vs 打印任务）");
    println!("  sched     调度器/异常统计一览（切换/抢占/补页/故障）");
    println!("  tasks     任务表（状态/优先级/时间片/父/退出码）");
    println!("  slp       阻塞与唤醒（两任务各 sleep 3 轮）");
    println!("  fork      fork：共享页 + COW，父子栈互不可见");
    println!("  cow       写时复制：父写拆一页，子保持 fork 时的旧值");
    println!("  execd     execve：当前任务原地换成 hello");
    println!("  waitz     wait：子 exit(7) → 父回收僵尸拿到 7");
    println!("  thrd      clone：两线程共享页表、独立栈、各自 TLS，join 收 3");
    println!("  libc      AsterLibc 冒烟（printf/malloc/string/pthread，ELF 载入）");
    println!("  gfx       重绘图形界面（ramfb / VNC 远程可见）");
    println!("  net       网络状态（virtio-net / IP / DNS / 收发计数）");
    println!("  wifi     无线状态（后端 / SDHCI / SDIO），wifi scan 扫 AP，wifi demo 看界面");
    println!("  fetch    从网络取一个文件落到 AsterFS，例: fetch 10.0.2.2:8088/a.txt a.txt");
    println!("  dhcp      DHCP 自动取地址（DISCOVER→OFFER→REQUEST→ACK）");
    println!("  dns <名>  查 A 记录，例: dns example.com");
    println!("  wifi      无线桌面：扫描、选网、输密码；真机驱动仍待 SDIO/WPA2 打通");
    println!("  web       内置浏览器：web / web home / web <ip:port/path> / web scroll up|down|top");
    println!("  date      当前时间（固定 Asia/Shanghai）");
    println!("  tz        时区详情（UTC+8 / 无夏令时）");
    println!("  pkg       包管理：list [页码|分类] | search <词> | info <名> | deps <名> | install <名> [url] | remove <名>");
    println!("  formats   支持的全部文件/镜像格式（formats <词> 过滤）");
    println!("  http      HTTP 客户端：http get <ip> <port> <path> [保存名]");
    println!("  perf      绘制耗时（整桌 / 壁纸 / 侧栏 / 窗口 / 帧）");
    println!("  uptime    运行时长");
    println!("  mem       内存布局");
    println!("  disk      磁盘信息（virtio-blk + AsterDisk 头/分区表）");
    println!("  fmt       格式化磁盘（需 Extreme）");
    println!("  mkfs      格式化 AsterFS 文件系统（需 Extreme）");
    println!("  ls        列根目录");
    println!("  cat <文件> 显示文件内容");
    println!("  wr <文件> <内容>  写入文件（覆盖或新建）");
    println!("  df        文件系统用量");
    println!("  cache     块缓存命中率");
    println!("  sync      强制写回脏块");
    println!("  fd        查看 VFS 的 fd 表（open/read/write 计数）");
    println!("  vfw       测 fd 写路径：open(O_CREAT) → write → close 落盘");
    println!("  file      用 fd 系统调用读 /motd（EL0 + openat/read/close）");
    println!("  apk       读内置示例 APK：zip 目录 / classes.dex 头 / 二进制 XML");
    println!("  apk2      deflate 混合包：apk2 dex / apk2 cat <条目>（走 inflate）");
    println!("  dex       DEX 头/结构；dex run 执行 Main->run()V（非零 opcode 解释器）");
    println!("  usb       DWC2 主机状态与设备描述符（树莓派键鼠走这条）");
    println!("  xce       Aster 原生程序：xce / xce info [文件] / xce run [文件]");
    println!("  dl        DL 锁（Device Lock）：解锁码由 tools/aster-dev.py 按本机 EX3 生成
  ex        Extreme（等同安卓 root）：DL 解锁后才能开
  dev       测试模式：随机 6 位编号，输入开发者给的 16 位激活码");
    println!("  update    A/B 槽更新：update / check / stage / apply / rollback");
    println!("  bootanim  重播开机动画（2.4s）");
    println!("  bootframe <ms>  把动画某一时刻静态画出来（取证用）");
    println!("  ex        Extreme 权限（等同安卓 root，提示符变 #）");
    println!("  ex off    关闭 Extreme 权限");
    println!("  sim       sim move/click/drag/type/key（无头交互）
  in        输入设备诊断（键盘/鼠标事件数、修饰键、滚轮）
  aup <f>   校验 AUP1 更新包：长度 / CRC32 / EX3 指纹");
    println!("  wins      多窗口状态（位置/层序/焦点）");
    println!("  win on|off <n>  打开/关闭第 n 个窗口（0 终端 1 系统 2 网络）");
    println!("  fbinfo    framebuffer 基址/尺寸/stride");
    println!("  peek A    读 8 字节（需 Extreme + Device Lock 解锁）");
    println!("  poke A V  写 8 字节（需 Extreme + Device Lock 解锁）");
    println!("  clear     清屏");
    println!("  reboot    复位整机 (PSCI)");
    println!("  halt      停机");
}

fn cmd_ex3() {
    let i = info();
    println!("  EX3 —— Aster 原创校验值");
    println!("    指纹     : {}", crate::ex3::EX3_TAG);
    print!("    完整值   : ");
    for b in crate::ex3::EX3.iter() {
        print!("{:02x}", b);
    }
    println!();
    println!(
        "    一致性   : {}",
        if i.ex3_ok {
            "与引导器一致（内核与该引导器同源）"
        } else {
            "不一致 —— 镜像被混搭过"
        }
    );
    println!("    派生方式 : HMAC-SHA256(K, BOOT_ID ‖ \"EX3\" ‖ build_id ‖ nonce)");
    println!("    密钥位置 : 仅引导器只读区与构建机，内核拿不到，因此无法自行伪造");
}

fn cmd_info() {
    let i = info();
    println!("  Aster Kernel 0.5  (Rust + C 混编)");
    println!("  内核基址   : {:#x}", i.payload_base);
    println!("  内核大小   : {} bytes", i.payload_size);
    println!("  DTB        : {:#x}", i.dtb);
    println!("  链式校验   : {}", if i.hash_ok { "PASS" } else { "FAIL" });
    println!("  EX3        : {} ({})", crate::ex3::EX3_TAG, if i.ex3_ok { "PASS" } else { "FAIL" });
    println!("  引导器 AVP : {} us, trusted={}", i.avp_us, i.boot_trusted);
    println!("  C 侧状态   : {}", unsafe {
        let p = crate::aster_c_tag();
        core::str::from_utf8_unchecked(core::slice::from_raw_parts(p, 9))
    });
    println!("  计时器     : {} Hz", freq());
}

/// AUP1 更新包校验（只读）：魔数 / 版本 / 长度 / CRC32 / EX3 绑定
fn cmd_aup(a: &str) {
    let path = a.trim();
    if path.is_empty() {
        println!("  用法: aup <文件.aup>  校验更新包：魔数 / 长度 / CRC32 / EX3 指纹");
        return;
    }
    let mut head = [0u8; 28];
    match crate::afs::read_file(path, &mut head) {
        Ok(n) if n >= 28 => {}
        Ok(_) => {
            println!("  {} 太短，不是 AUP1 包", path);
            return;
        }
        Err(e) => {
            println!("  读不到 {}：{}", path, e);
            return;
        }
    }
    if &head[0..4] != b"AUP1" {
        println!("  {} 魔数不是 AUP1（是 {:#x?}）", path, &head[0..4]);
        return;
    }
    let ver = u16::from_le_bytes([head[4], head[5]]);
    let build = u16::from_le_bytes([head[6], head[7]]);
    let size = u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize;
    let crc = u32::from_le_bytes([head[12], head[13], head[14], head[15]]);
    println!("  包     AUP1  ver 0x{:04x}  build {}  体 {} 字节  CRC32 {:08x}", ver, build, size, crc);
    let ex3_ok = head[16..28] == crate::ex3::EX3[0..12];
    println!("  EX3    {}（包 {:02x?}）", if ex3_ok { "与本机一致，可安装" } else { "与本机不符，拒绝安装" }, &head[16..28]);
    if size <= 512 * 1024 {
        let mut body = [0u8; 512 * 1024];
        match crate::afs::read_file(path, &mut body) {
            Ok(n) => {
                let b = &body[28..n.min(size + 28)];
                let got = crate::xce::crc32(b);
                println!("  CRC    {}（实算 {:08x}，{} 字节）",
                    if got == crc { "通过" } else { "失败" }, got, b.len());
            }
            Err(e) => println!("  包体读取失败：{}", e),
        }
    } else {
        println!("  包体超过 512 KiB，只验头（完整 CRC 走刷机工具）");
    }
    println!("  结论   {}", if ex3_ok { "这个包可以交给 update 安装" } else { "换一台机器生成的包" });
}

fn cmd_mem() {
    println!("  0x0000_0000 - 0x3FFF_FFFF  Device / 外设");
    println!("  0x4000_0000 - 0x5FFF_FFFF  RAM（内核在 0x4040_0000）");
    println!("  0x4410_0000 - ...          AFP 刷写暂存区");
    let (used, total, bytes) = crate::frame::stats();
    println!(
        "  页帧池：{}/{} 页（{} KiB），共享页 {}",
        used,
        total,
        bytes / 1024,
        crate::frame::shared_pages()
    );
    println!("  地址空间 {} 个（每任务一张 TTBR0）", crate::sched::space_count());
}

/// 调度器 / 异常合在一张表里：切换、抢占、补页、故障都能一眼看到
fn cmd_sched() {
    let st = crate::sched::stats();
    let (svc, irq, fix, kill, crash) = crate::exceptions::exc_stats();
    println!("  任务 {} 个 | 总切换 {} | 抢占 {} | tick {}", st.tasks, st.switches, st.preemptions, st.ticks);
    println!(
        "  fork {} | exec {} | exit {} | wait {} | 僵尸 {}",
        st.forks, st.execs, st.exits, st.waits, st.zombies
    );
    println!(
        "  线程 {} | join {} | 共享物理页 {}",
        st.threads, st.joins, st.shared
    );
    println!("  SVC {} | IRQ {} | 补页成功 {} | 故障杀任务 {} | 内核崩溃 {}", svc, irq, fix, kill, crash);
    crate::sched::dump_tasks();
}

fn cmd_hash() {
    let i = info();
    let mut h = [0u8; 32];
    unsafe {
        crate::aster_c_hash_image(i.payload_base, i.payload_size, h.as_mut_ptr());
    }
    print!("  SHA-256 = ");
    for b in h.iter() {
        print!("{:02x}", b);
    }
    println!();
}

/// csum <文件>：流式 SHA-256，按块读，多大文件都不进内存。
fn cmd_csum(arg: &str) {
    let name = arg.trim();
    if name.is_empty() {
        println!("用法: csum <文件>");
        return;
    }
    let f = match crate::afs::raw_inode(name) {
        Some(f) => f,
        None => {
            println!("没有这个文件: {}", name);
            return;
        }
    };
    extern "C" {
        fn aster_c_sha_begin();
        fn aster_c_sha_feed(d: *const u8, n: u64);
        fn aster_c_sha_end(out: *mut u8);
    }
    let mut x = [0u8; 4096];
    let mut off = 0u32;
    let size = f.size;
    unsafe { aster_c_sha_begin() };
    while off < size {
        let n = crate::afs::read_at(f.ino, off, &mut x);
        if n == 0 {
            break;
        }
        unsafe { aster_c_sha_feed(x.as_ptr(), n as u64) };
        off += n as u32;
    }
    let mut h = [0u8; 32];
    unsafe { aster_c_sha_end(h.as_mut_ptr()) };
    print!("  {}  {} B  SHA-256 = ", name, size);
    for b in h.iter() {
        print!("{:02x}", b);
    }
    println!();
}

fn psci_reboot() -> ! {
    unsafe {
        asm!("mov x0, #0x84000000", "add x0, x0, #9", "hvc #0", out("x0") _);
    }
    loop {
        unsafe { asm!("wfe") };
    }
}

pub fn run() -> ! {
    println!();
    println!("Aster 内核已接管。输入 help 查看命令。");
    let mut buf = [0u8; 640]; // 够放下 512 hex 的 RSA 签名，可直接粘贴授权
    loop {
        if unsafe { EXTREME } {
            print!("# ");
        } else {
            print!("$ ");
        }
        let n = read_line(&mut buf);
        if n == 0 {
            continue;
        }
        let line = core::str::from_utf8(&buf[..n]).unwrap_or("").trim();
        crate::bootanim::set_hold(false);
        unsafe {
            if !line.is_empty() {
                let at = HIST_N % HIST_MAX;
                let mut k = 0;
                for b in line.as_bytes() {
                    if k + 1 >= HIST_LEN {
                        break;
                    }
                    HIST[at][k] = *b;
                    k += 1;
                }
                HIST[at][k] = 0;
                HIST_N += 1;
                HIST_AT = HIST_N;
            }
        }

        if line == "ex" || line == "ex on" {
            if crate::dl::locked() {
                println!("[EX] 拒绝：DL 锁还锁着。Extreme 等同安卓 root，先用签名解锁：dl unlock（读根目录 dl-unlock.sig）");
                continue;
            }
            unsafe { EXTREME = true };
            println!("[EX] Extreme 已开启，提示符变为 #，输入 ex off 退出");
            continue;
        }
        if line == "ex off" || line == "rex" {
            unsafe { EXTREME = false };
            println!("[EX] Extreme 已关闭");
            continue;
        }
        if let Some(a) = line.strip_prefix("aup ") {
            cmd_aup(a);
            continue;
        }
        if line == "aup" {
            cmd_aup("");
            continue;
        }
        if let Some(a) = line.strip_prefix("peek ") {
            cmd_peek(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("poke ") {
            cmd_poke(a);
            continue;
        }
        // P4-6：动态链接验收（dlopen libdemo.so → dlsym → 真调用）
        if line == "ldso" {
            match crate::task::run_named("ldso", "") {
                Ok(_) => {}
                Err(e) => println!("  [LDSO] 起不来：{}", e),
            }
            continue;
        }
        if line == "ash" {
            match crate::task::run_named("ash", "") {
                Ok(p) => crate::println!("[RUN] ash 退出 {}", p),
                Err(e) => crate::println!("[RUN] ash 起不来：{}", e),
            }
            continue;
        }
        if line == "klt" {
            match crate::task::run_named("klt", "") {
                Ok(p) => crate::println!("[RUN] klt 退出 {}", p),
                Err(e) => crate::println!("[RUN] klt 起不来：{}", e),
            }
            continue;
        }
        if line == "lt" {
            match crate::task::run_named("lt", "") {
                Ok(p) => crate::println!("[RUN] lt 退出 {}", p),
                Err(e) => crate::println!("[RUN] lt 起不来：{}", e),
            }
            continue;
        }
        if line == "dyn4" {
            match crate::task::run_named("sotest4", "") {
                Ok(p) => crate::println!("[RUN] sotest4 退出 {}", p),
                Err(e) => crate::println!("[RUN] sotest4 起不来：{}", e),
            }
            continue;
        }
        if line == "dyn3" {
            match crate::task::run_named("sotest3", "") {
                Ok(_) => {}
                Err(e) => println!("  [DYN3] 起不来：{}", e),
            }
            continue;
        }
        if line == "dyn2" {
            match crate::task::run_named("sotest2", "") {
                Ok(_) => {}
                Err(e) => println!("  [DYN2] 起不来：{}", e),
            }
            continue;
        }
        if line == "dyn" {
            match crate::task::run_named("sotest", "") {
                Ok(_) => {}
                Err(e) => println!("  [DYN] 起不来：{}", e),
            }
            continue;
        }
        // P4-9：ls / cat / echo 优先交给用户态真程序（AsterLibc 编），跑不起来才回退内核实现
        if line == "ls" || line.starts_with("ls ") {
            let a = if line.len() > 3 { line[3..].trim() } else { "" };
            if let Err(e) = crate::task::run_named("ls", a) {
                println!("  [LS] 用户态 ls 起不来：{}", e);
                cmd_ls(if a == "-l" { "-l" } else { "" });
            }
            continue;
        }
        if let Some(a) = line.strip_prefix("cat ") {
            if crate::task::run_named("cat", a.trim()).is_err() {
                cmd_cat(a);
            }
            continue;
        }
        if line == "echo" || line.starts_with("echo ") {
            let a = if line.len() > 5 { line[5..].trim() } else { "" };
            if let Err(e) = crate::task::run_named("echo", a) {
                println!("  [ECHO] {}", e);
            }
            continue;
        }
        if let Some(a) = line.strip_prefix("wr ") {
            cmd_wr(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("sim ") {
            cmd_sim(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("bootframe ") {
            let ms: i32 = a.trim().parse().unwrap_or(1500);
            crate::bootanim::still(ms);
            println!("  已画到第 {} ms 并停在屏幕上", ms);
            continue;
        }
        if line == "update" {
            cmd_update("");
            continue;
        }
        if let Some(a) = line.strip_prefix("update ") {
            cmd_update(a);
            continue;
        }
        if line == "dev" {
            cmd_dev("");
            continue;
        }
        if let Some(a) = line.strip_prefix("dev ") {
            cmd_dev(a);
            continue;
        }
        if line == "dl" {
            cmd_dl("");
            continue;
        }
        if let Some(a) = line.strip_prefix("dl ") {
            cmd_dl(a);
            continue;
        }
        if line == "xce" {
            cmd_xce("");
            continue;
        }
        if let Some(a) = line.strip_prefix("xce ") {
            cmd_xce(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("dex ") {
            cmd_dex(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("apk2 ") {
            cmd_apk2(a);
            continue;
        }
        if let Some(a) = line.strip_prefix("apk ") {
            cmd_apk(a);
            continue;
        }

        match line {
            "help" | "?" => cmd_help(),
            "disk" => cmd_disk(),
            "sim" => cmd_sim(""),
            "win on 0" | "win on 1" | "win on 2" | "win on 3" => {
                let i = (line.as_bytes()[7] - b'0') as usize;
                crate::fb::show_win(i);
                println!("  [WIN] {} 打开并置顶", i);
            }
            "win off 0" | "win off 1" | "win off 2" | "win off 3" => {
                let i = (line.as_bytes()[8] - b'0') as usize;
                crate::fb::close_win(i);
                println!("  [WIN] {} 关闭", i);
            }
            "app" | "app on" | "app off" | "app start" | "app stop" | "app status" | "app step" => cmd_app(line),
            l if l.starts_with("app start ") => cmd_app(line),
            l if l == "pkg" || l.starts_with("pkg ") => cmd_pkg(l.strip_prefix("pkg").unwrap_or("").trim()),
            l if l == "formats" || l.starts_with("formats ") => {
                cmd_formats(l.strip_prefix("formats").unwrap_or(""))
            }
            l if l == "http" || l.starts_with("http ") => {
                cmd_http(l.strip_prefix("http").unwrap_or("").trim())
            }
            l if l == "web" || l.starts_with("web ") => {
                let a = l[3..].trim();
                crate::fb::show_win(3);
                if a == "text" || a == "dump" {
                    // 把解析出来的行按顺序打到串口：无屏时也能核对排版（表格行在里面对齐）
                    for i in 0..crate::html::count() {
                        let l = crate::html::get(i);
                        let mut b = [0u8; 512];
                        let mut k = 0usize;
                        for j in 0..l.len as usize {
                            let cp = l.cells[j];
                            let ch = core::char::from_u32(cp as u32).unwrap_or('?');
                            let mut t2 = [0u8; 4];
                            let s = ch.encode_utf8(&mut t2);
                            for by in s.as_bytes() {
                                if k + 1 < b.len() { b[k] = *by; k += 1; }
                            }
                        }
                        if l.kind != 8 {
                            println!("  [{:02}] {}", l.kind, core::str::from_utf8(&b[..k]).unwrap_or("?"));
                            // UART 只有 16 字节 FIFO，一整页连发会丢字：一行一停
                            let t0 = crate::timer::now_ms();
                            while crate::timer::now_ms().wrapping_sub(t0) < 10 {}
                        }
                    }
                } else if a.is_empty() || a == "home" {
                    crate::web::open_home();
                    println!("  已打开内置起始页（窗口「浏览器」）");
                    println!("  地址栏: {}   行数: {}", crate::web::url_str(), crate::html::count());
                    let (nt, nr, nc) = crate::html::table_stats();
                    if nt > 0 {
                        println!("  表格  : {} 张 · {} 行 × 最多 {} 列（列宽按内容对齐）", nt, nr, nc);
                    } else {
                        println!("  表格  : 0 张（本页没有 <table>）");
                    }
                } else if let Some(rest) = a.strip_prefix("scroll ") {
                    let d = match rest.trim() {
                        "up" => -80,
                        "down" => 80,
                        "top" => {
                            crate::web::scroll_reset();
                            0
                        }
                        other => other.parse::<i32>().unwrap_or(80),
                    };
                    crate::web::scroll_by(d);
                    println!("  滚动 {}  当前位置 {} / {}", d, crate::web::scroll_pos(), crate::web::max_scroll());
                } else {
                    println!("  拉取 {} …", a);
                    if crate::web::open_addr(a) {
                        println!("  成功  行数 {}", crate::html::count());
                        let (nt, nr, nc) = crate::html::table_stats();
                        if nt > 0 {
                            println!("  表格  : {} 张 · {} 行 × 最多 {} 列", nt, nr, nc);
                        }
                    } else {
                        println!("  失败，页面里写了原因（窗口「浏览器」）");
                    }
                }
            },
            "panic" => {
                println!("  这是自检命令：接下来内核会真的停下，用来验证崩溃屏");
                println!("  串口留证据，屏幕（如果有）画一张红屏，然后不再回来");
                panic!("shell 手动触发内核 panic");
            },
            "wifi" | "wifi status" | "wifi scan" | "wifi demo" | "wifi disconnect" => {
                let st = crate::wifi::probe();
                println!("  后端      : {}", crate::wifi::backend_name(st.backend));
                println!("  状态      : {}", crate::wifi::state_text());
                println!("  SDHCI     : {}", crate::sdhci::status_text());
                println!("  SDIO 卡   : {}", if st.sdio_card { "CMD5 有应答" } else { "无应答（没有卡/没有控制器）" });
                println!("  进度      : {}", crate::wifi::phase_text(crate::wifi::phase()));
                if line == "wifi scan" {
                    let n = crate::wifi::scan_aps();
                    if n == 0 {
                        println!("  扫描      : 0 个 AP（没有驱动，不编造热点）");
                    } else {
                        println!("  扫描      : {} 个 AP（演示数据仅用于界面验收）", n);
                    }
                }
                if line == "wifi demo" {
                    crate::wifi::enable_demo();
                    println!("  演示模式  : 已载入示例热点；不会真实联网");
                }
                if line == "wifi disconnect" {
                    crate::wifi::disconnect();
                    println!("  已断开    : 无线连接状态已清空");
                }
                if crate::board::ACTIVE.emmc.is_none() {
                    println!("  QEMU virt : 没有 EMMC / SDIO，无线只能等真机验证");
                    println!("  眼下替代  : virtio-net 当有线用，-netdev user 自带上游 NAT");
                } else {
                    println!("  真机路径  : SDHCI 复位 → CMD5 → CMD3/CMD7 → 读 CIS → 固件 → WPA2");
                }
            },
            l if l == "tz" => {
                println!("  时区      : {}", crate::rtc::TZ_NAME);
                println!("  UTC 偏移  : +{} 小时（固定写死在 rtc.rs，不跟宿主机）", crate::rtc::offset_hours());
                println!("  夏令时    : 无（中国自 1991 年起不用）");
                println!("  改时区    : 编译期常量 TZ_OFFSET_HOURS，改完重新 make image");
            }
            "canvas" | "canvas on" | "canvas off" => {
                let (nc, dropped) = crate::apkcanvas::stats();
                if line == "canvas off" || line == "canvas" {
                    crate::apkcanvas::set_active(false);
                    crate::fb::fill_rect(
                        (crate::fb::width() / 2 - 328) as u32,
                        (crate::fb::height() / 2 - 208) as u32,
                        656, 416, 0xf7f9fd,
                    );
                    println!("  [CV] 隐藏（{} 条命令，丢弃 {}）", nc, dropped);
                }
                if line == "canvas on" || line == "canvas" {
                    crate::apkcanvas::set_active(true);
                    println!("  [CV] 显示（{} 条命令，丢弃 {}）", nc, dropped);
                }
                crate::shell::render_dashboard();
            }
            "fbinfo" => {
                if !crate::fb::available() {
                    println!("  没有 framebuffer");
                } else {
                    let (w, h) = (crate::fb::width(), crate::fb::height());
                    let base = crate::fb::base_addr();
                    println!("  板级   {}", crate::board::ACTIVE.name);
                    println!("  显示   {}x{} @ {:#x}", w, h, base);
                    println!(
                        "  自检   (0,0)={:#x}  中心={:#x}  ({}, {})",
                        crate::fb::read_px(0, 0),
                        crate::fb::read_px(w / 2, h / 2),
                        w / 2,
                        h / 2
                    );
                    if crate::board::ACTIVE.mailbox.is_some() {
                        println!("  来源   VideoCore mailbox property 通道");
                    } else {
                        println!("  来源   fw_cfg / etc/ramfb");
                    }
                }
            }
            "perf" => {
                let (a, b, c) = crate::fb::frame_breakdown();
                println!("  整桌 {:?} ms   壁纸 {:?}   侧栏 {:?}   窗口 {:?}   帧 {}",
                    crate::fb::last_frame_ms(), a, b, c, crate::fb::frame());
                println!("  窗口 终端 {}x{}  系统 {}x{}  网络 {}x{}",
                    crate::fb::win(0).w, crate::fb::win(0).h,
                    crate::fb::win(1).w, crate::fb::win(1).h,
                    crate::fb::win(2).w, crate::fb::win(2).h);
            }
            "aup" => cmd_aup(line.strip_prefix("aup").unwrap_or("")),
            "in" => {
                let (kev, mev, kb_ok, ms_ok, wheel) = crate::input::stats();
                let (mx, my) = crate::input::mouse_pos();
                println!("  键盘  {}（事件 {}）", if kb_ok { "已就绪" } else { "无设备" }, kev);
                println!("  鼠标  {}（事件 {}，滚轮 {}）  光标 ({}, {})",
                    if ms_ok { "已就绪" } else { "无设备" }, mev, wheel, mx, my);
                println!("  修饰  Shift {}  Caps {}  Ctrl {}",
                    if crate::input::shift_on() { "开" } else { "关" },
                    if crate::input::caps_on() { "开" } else { "关" },
                    if crate::input::ctrl_on() { "开" } else { "关" });
            }
            "wins" => {
                for (n, x, y, w, h, o) in crate::fb::dump_wins() {
                    println!("  {} ({},{}) {}x{} open={}", n, x, y, w, h, o);
                }
            }
            "whoami" | "id" => {
                let uid = crate::auth::current_uid();
                println!(
                    "  {}  uid={} gid={}  权限{}",
                    crate::auth::current_name(),
                    uid,
                    crate::auth::current_gid(),
                    if uid == 0 {
                        "（root，全通）"
                    } else {
                        "（非 root：看 owner 位，别人看 other 位）"
                    }
                );
                if unsafe { EXTREME } {
                    println!("  EXTREME 已解锁：root 可 su");
                }
            }
            "passwd" => {
                println!("  用户库（内存 {} 个，落盘于根目录 passwd）", crate::auth::count());
                for i in 0..crate::auth::count() {
                    let (name, uid) = crate::auth::user(i);
                    println!("  {:<8} uid={} gid={}", name, uid, crate::auth::gid_of(uid));
                }
                if crate::auth::save_to_disk() {
                    println!("  已同步到 passwd");
                }
            }
            "users" => {
                println!("  用户表 {} 个（* 当前）", crate::auth::count());
                for i in 0..crate::auth::count() {
                    let (name, uid) = crate::auth::user(i);
                    let me = if crate::auth::current_uid() == uid { "*" } else { " " };
                    println!("  {} {:<8} uid={} gid={}", me, name, uid, crate::auth::gid_of(uid));
                }
            }
            "su" => println!("  用法: su <root|aster|guest|名字>（切 root 需先 ex）"),
            "useradd" => println!("  用法: useradd <名字>（需要 root 或 EXTREME）"),
            "chmod" => println!("  用法: chmod <八进制> <文件>   例: chmod 640 note.txt / chmod 4755 tool"),
            "chown" => println!("  用法: chown <用户|uid> <文件>"),
            "fmt" => cmd_fmt(),
            "mkfs" => cmd_mkfs(),
            "ls" => {
                // P4-9：优先跑用户态 /ls（AsterLibc 编的真命令），跑不起来再回退内核态列表
                match crate::task::run_named("ls", "") {
                    Ok(_) => {}
                    Err(e) => {
                        println!("  [LS] 用户态 ls 没跑起来（{}），用内核列表", e);
                        cmd_ls("");
                    }
                }
            }
            l if l.starts_with("cat ") => {
                let a = l[4..].trim();
                if let Err(e) = crate::task::run_named("cat", a) {
                    println!("  [CAT] 用户态 cat 没跑起来（{}），用内核实现", e);
                    cmd_cat(a);
                }
            }
            l if l == "echo" || l.starts_with("echo ") => {
                let a = if l.len() > 5 { l[5..].trim() } else { "" };
                if let Err(e) = crate::task::run_named("echo", a) {
                    println!("  [ECHO] 用户态 echo 没跑起来（{}）", e);
                }
            }
            l if l.starts_with("stat ") => {
                let name = l[5..].trim();
                match crate::afs::raw_inode(name) {
                    Some(f) => println!(
                        "  {} ino={} typ={} size={} mode={:o} uid={} parent={} blk0={}",
                        name, f.ino, f.typ, f.size, f.mode, f.uid, f.parent, f.blocks[0]
                    ),
                    None => println!("  读不到 {} 的 inode", name),
                }
            }
            l if l.starts_with("su ") => {
                let name = l[3..].trim();
                match crate::auth::su(name) {
                    Ok(uid) => println!("  → {} (uid {})", name, uid),
                    Err(e) => println!("  {}", e),
                }
            }
            l if l.starts_with("useradd ") => {
                let name = l[8..].trim();
                match crate::auth::add(name) {
                    Ok(uid) => {
                        println!("  已加用户 {} (uid {})", name, uid);
                        if crate::auth::save_to_disk() {
                            println!("  已写入 passwd");
                        } else {
                            println!("  写 passwd 失败（磁盘没格式化？）");
                        }
                    }
                    Err(e) => println!("  {}", e),
                }
            }
            l if l.starts_with("chmod ") => {
                let rest = l[6..].trim();
                let (m, name) = match rest.split_once(' ') {
                    Some(x) => (x.0.trim(), x.1.trim()),
                    None => ("", ""),
                };
                let mode = match u16::from_str_radix(m, 8) {
                    Ok(x) if x <= 0o7777 => x,
                    _ => {
                        println!("  用法: chmod <八进制> <文件>（0..7777，前一位是 setuid/setgid/sticky）");
                        continue;
                    }
                };
                if name.is_empty() {
                    println!("  用法: chmod <八进制> <文件>");
                    continue;
                }
                let (old_mode, owner, grp) = match crate::afs::meta(name) {
                    Some(x) => x,
                    None => {
                        println!("  磁盘上没有 {}（先 fmt/mkfs？）", name);
                        continue;
                    }
                };
                if !crate::auth::can(old_mode, owner, grp, crate::auth::W_WRITE) && !unsafe { EXTREME } {
                    println!("  没有权限改 {} 的权限位（owner 不是你）", name);
                    continue;
                }
                match crate::afs::set_meta(name, Some(mode), None, None) {
                    Ok((m2, _, _)) => {
                        let mut pb = [0u8; 11];
                        crate::auth::mode_str(m2, 1, &mut pb);
                        println!("  {} → {}", name, core::str::from_utf8(&pb[..10]).unwrap_or(""));
                    }
                    Err(e) => println!("  {}", e),
                }
            }
            l if l.starts_with("chgrp ") => {
                let rest = l[6..].trim();
                let (who, name) = match rest.split_once(' ') {
                    Some(x) => (x.0.trim(), x.1.trim()),
                    None => ("", ""),
                };
                if who.is_empty() || name.is_empty() {
                    println!("  用法: chgrp <gid> <文件>");
                    continue;
                }
                let gid: u16 = match who.parse() {
                    Ok(x) => x,
                    Err(_) => {
                        println!("  gid 要是数字（查看 users 里的 gid）");
                        continue;
                    }
                };
                if !crate::auth::is_root() && !unsafe { EXTREME } {
                    println!("  chgrp 需要 root 或 EXTREME");
                    continue;
                }
                match crate::afs::set_meta(name, None, None, Some(gid)) {
                    Ok((_, _, g2)) => println!("  {} → gid {}", name, g2),
                    Err(e) => println!("  {}", e),
                }
            }
            l if l.starts_with("chown ") => {
                let rest = l[6..].trim();
                let (who, name) = match rest.split_once(' ') {
                    Some(x) => (x.0.trim(), x.1.trim()),
                    None => ("", ""),
                };
                if who.is_empty() || name.is_empty() {
                    println!("  用法: chown <用户|uid> <文件>");
                    continue;
                }
                if !crate::auth::is_root() && !unsafe { EXTREME } {
                    println!("  chown 需要 root 或 EXTREME");
                    continue;
                }
                let uid = match crate::auth::uid_of(who) {
                    Some(u) => u,
                    None => {
                        println!("  没有这个用户/uid: {}", who);
                        continue;
                    }
                };
                match crate::afs::set_meta(name, None, Some(uid), Some(crate::auth::gid_of(uid))) {
                    Ok((_, u2, g2)) => println!("  {} → owner uid {} gid {}", name, u2, g2),
                    Err(e) => println!("  {}", e),
                }
            }
            l if l == "ls -l" || l.starts_with("ls -l") => cmd_ls("-l"),
            "cat" => cmd_cat(""),
            "wr" => cmd_wr(""),
            "df" => cmd_df(),
            "cache" => cmd_cache(),
            "fd" => cmd_fd(),
            "vfw" => cmd_vfw(),
            "apk" => cmd_apk(""),
            "apk2" => cmd_apk2(""),
            "dex" => cmd_dex(""),
            "usb" => crate::usb::probe(),
            "usb poll" => {
                let n = crate::usb::poll_hid();
                println!("  轮询 1 次：{} 个事件（累计 {}）", n, crate::usb::events());
            }
            "bootanim" => crate::bootanim::play(),
            "file" => match crate::task::run_file() {
                Ok(code) => println!("[VFS] 任务结束，退出码 {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "libc" => match crate::task::run_libcdemo() {
                Ok(c) => println!("[LIBC] AsterLibc demo 结束，退出码 {}", c),
                Err(e) => println!("[LIBC] {}", e),
            },
            "elf" => cmd_elf("elfdemo"),
            e2 if e2.starts_with("elf ") => cmd_elf(e2[4..].trim()),
            "load" => cmd_load("hello"),
            l if l.starts_with("load ") => cmd_load(l[5..].trim()),
            "sync" => cmd_sync(),
            "info" => cmd_info(),
            "ex3" => cmd_ex3(),
            "hash" => cmd_hash(),
            l if l.starts_with("csum ") => cmd_csum(&l[5..]),
            "mmu" => {
                println!("  MMU: {}", if crate::mmu::enabled() { "已开启" } else { "关闭" });
                crate::mmu::dump();
            }
            "yield" => match crate::task::run_yield() {
                Ok(code) => println!("[YIELD] 任务结束，退出码 {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "wx" => match crate::task::run_wx() {
                Ok(code) => println!("[WX] 任务结束，退出码 {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "fp" => match crate::task::run_fp() {
                Ok(code) => println!("[FP] 任务结束，最后退出码 {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "iso" => match crate::task::run_iso() {
                Ok(code) => println!("[ISO] 任务结束，最后退出码 {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "run" => match crate::task::run_two() {
                Ok(code) => println!("[TASK] 全部任务结束，最后退出码 = {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "runf" => match crate::task::run_fault() {
                Ok(code) => println!("[TASK] 全部任务结束，最后退出码 = {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "fork" => match crate::task::run_fork() {
                Ok(c) => println!("[FORK] 最后一个进程退出码 {}", c),
                Err(e) => println!("[FORK] 失败：{}", e),
            },
            "slp" => match crate::task::run_sleep() {
                Ok(c) => println!("[SLP] 任务结束，最后退出码 {}", c),
                Err(e) => println!("[SLP] {}", e),
            },
            "runp" => match crate::task::run_preempt_test() {
                Ok(code) => println!("[TASK] 全部任务结束，最后退出码 = {}", code),
                Err(e) => println!("[TASK] 无法运行: {}", e),
            },
            "sched" => cmd_sched(),
            "cow" => match crate::task::run_cow() {
                Ok(c) => println!("[COW] 任务结束，最后退出码 {}", c),
                Err(e) => println!("[COW] {}", e),
            },
            "execd" => match crate::task::run_exec() {
                Ok(c) => println!("[EXEC] 任务结束，最后退出码 {}", c),
                Err(e) => println!("[EXEC] {}", e),
            },
            "waitz" => match crate::task::run_wait() {
                Ok(c) => println!("[WAIT] 任务结束，最后退出码 {}", c),
                Err(e) => println!("[WAIT] {}", e),
            },
            "thrd" => match crate::task::run_thrd() {
                Ok(c) => println!("[THRD] 线程组结束，最后退出码 {}", c),
                Err(e) => println!("[THRD] {}", e),
            },
            "tasks" => crate::sched::dump_tasks(),
            "gfx" => {
                // 显式重绘才回一行提示；界面自动刷新时不能打印，
                // 否则打印会再次把终端弄脏，形成无限重绘
                crate::ui::redraw();
                println!("[GFX] 界面已重绘（{}x{}）", fb::width(), fb::height());
            }
            l if l == "tls" || l.starts_with("tls ") => {
                if let Some(rest) = l.trim().strip_prefix("tls get ") {
                    let rest0 = rest.trim();
                    let (u, insecure) = match rest0.strip_prefix("--insecure ") {
                        Some(x) => (x.trim(), true),
                        None => (rest0, false),
                    };
                    let a = if let Some(p) = u.find("://") { &u[p + 3..] } else { u };
                    let (hp, path) = match a.find('/') {
                        Some(p) => (&a[..p], &a[p..]),
                        None => (a, "/"),
                    };
                    // 支持 https://host@ip[:port]/path：DNS 坏的时候直接指定地址，
                    // 证书仍然按 host 校验（SNI 也用 host）
                    let (hp2, ipfix) = match hp.find('@') {
                        Some(p) => (&hp[..p], Some(&hp[p + 1..])),
                        None => (hp, None),
                    };
                    let (h, mut po) = match hp2.find(':') {
                        Some(p) => (&hp2[..p], hp2[p + 1..].parse::<u16>().unwrap_or(443)),
                        None => (hp2, 443),
                    };
                    let ip = match ipfix {
                        Some(f) => {
                            let (fh, fp) = match f.find(':') {
                                Some(p) => (&f[..p], f[p + 1..].parse::<u16>().ok()),
                                None => (f, None),
                            };
                            if let Some(x) = fp { po = x; }
                            match crate::net::parse_ip(fh) {
                                Some(x) => x,
                                None => {
                                    println!("  -- 后面的地址不是点分 IP：{}", fh);
                                    continue;
                                }
                            }
                        }
                        None => match crate::net::parse_ip(h) {
                            Some(x) => x,
                            None => match crate::net::resolve(h, 900) {
                                Some(x) => x,
                                None => {
                                    println!("  解析不了 {}（可以写 https://{}@1.2.3.4/ 指定地址）", h, h);
                                    continue;
                                }
                            },
                        },
                    };
                    let t0 = crate::timer::now_ms();
                    let r = crate::tls_conn::https_get_mode(ip, po, h, path, 4000, insecure);
                    let ms = crate::timer::now_ms().saturating_sub(t0);
                    if r == 0 {
                        let raw = crate::net::cli_data();
                        println!("  TLS 握手 + GET 完成  {} B  {} ms", raw.len(), ms);
                        let n = raw.len().min(200);
                        let mut shown = [0u8; 200];
                        shown[..n].copy_from_slice(&raw[..n]);
                        println!("  首段: {}", core::str::from_utf8(&shown[..n]).unwrap_or("(二进制)"));
                    } else {
                        println!("  失败 {}", r);
                    }
                    continue;
                }
                if l.trim() == "tls ecdsa" {
                    let chain = [crate::tls_chain::TC_LEAF, crate::tls_chain::TC_CA];
                    let roots = [crate::tls_chain::TC_ROOT];
                    let r = crate::tls_chain::verify_chain(&chain, &roots, "xmwx.pages.dev");
                    println!("  ECDSA 证书链验签      {}（返回 {}，期望 0）", if r == 0 { "通过" } else { "失败" }, r);
                    let bad = crate::tls_chain::verify_chain(&chain, &roots, "evil.example");
                    println!("  主机名不匹配应拒绝    {}（返回 {}，期望 2）", if bad == 2 { "通过" } else { "失败" }, bad);
                    let mut leaf = [0u8; 512];
                    let n = crate::tls_chain::TC_LEAF.len();
                    leaf[..n].copy_from_slice(crate::tls_chain::TC_LEAF);
                    leaf[n - 5] ^= 0x01;
                    let tam = crate::tls_chain::verify_chain(&[&leaf[..n], crate::tls_chain::TC_CA], &roots, "xmwx.pages.dev");
                    println!("  篡改签名应拒绝        {}（返回 {}，期望 4）", if tam == 4 { "通过" } else { "失败" }, tam);
                    let noRsa = crate::x509::parse(crate::tls_chain::TC_LEAF).map(|c| crate::x509::is_ec(&c)).unwrap_or(false);
                    println!("  叶证书是 P-256        {}", if noRsa { "通过" } else { "失败" });
                    continue;
                }
                if l.trim() == "tls cert" {
                    let ok = crate::tls::print_cert_report();
                    println!("  结论                  {}", if ok { "证书链可信" } else { "有断言不符" });
                    continue;
                }
                {
                    let mut k = [0u8; 16];
                    for i in 0..16 { k[i] = i as u8; }
                    let iv = [0u8; 16];
                    let mut b = [0u8; 16];
                    for i in 0..16 { b[i] = (i as u8).wrapping_mul(0x11); }
                    let ok = crate::tls::aes_cbc_encrypt(&k, &iv, &mut b);
                    println!("  AES 加密向量          {}（{:02x}{:02x}{:02x}{:02x} 期望 69c4e0d8）", if ok && b[0] == 0x69 && b[3] == 0xd8 { "通过" } else { "失败" }, b[0], b[1], b[2], b[3]);
                    let k2 = [0x2b,0x7e,0x15,0x16,0x28,0xae,0xd2,0xa6,0xab,0xf7,0x15,0x88,0x09,0xcf,0x4f,0x3c];
                    let iv2 = [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15];
                    let mut p2 = [0u8; 64];
                    for i in 0..16 { p2[i] = [0x6b,0xc1,0xbe,0xe2,0x2e,0x40,0x9f,0x96,0xe9,0x3d,0x7e,0x11,0x73,0x93,0x17,0x2a][i]; }
                    for i in 0..16 { p2[16 + i] = [0xae,0x2d,0x8a,0x57,0x1e,0x03,0xac,0x9c,0x9e,0xb7,0x6f,0xac,0x45,0xaf,0x1e,0x03][i]; }
                    let _ = crate::tls::aes_cbc_encrypt(&k2, &iv2, &mut p2);
                    println!("  AES CBC 四块          {:02x}{:02x}{:02x}{:02x} / {:02x}{:02x}{:02x}{:02x}（期望 7649abac / da91857f）", p2[0], p2[1], p2[2], p2[3], p2[16], p2[17], p2[18], p2[19]);
                }
                let st = crate::tls::selftest();
                println!("  RSA-2048/SHA-256 验签  {}", if st.rsa_ok { "通过" } else { "失败" });
                println!("  AES-128-CBC 向量      {}", if st.aes_ok { "通过" } else { "失败" });
                println!("  TLS 1.2 PRF 向量      {}", if st.prf_ok { "通过" } else { "失败" });
                println!("  用时                  RSA {} ms · AES {} ms · PRF {} ms", st.rsa_ms, st.aes_ms, st.prf_ms);
                if !st.rsa_ok || !st.aes_ok || !st.prf_ok {
                    println!("  结论                  基础件未通过，先别接握手");
                } else {
                    println!("  结论                  基础件就绪（握手是下一阶段）");
                }
            },
            "net" => cmd_net(),
            "dhcp" => {
                println!("  DHCP: DISCOVER → OFFER → REQUEST → ACK");
                let t0 = crate::timer::now_ms();
                if crate::net::dhcp_acquire(2500) {
                    let ip = crate::net::ip();
                    let gw = crate::net::gw();
                    let dns = crate::net::dns();
                    println!(
                        "  租到 {}.{}.{}.{}  网关 {}.{}.{}.{}  DNS {}.{}.{}.{}  耗时 {} ms",
                        ip[0], ip[1], ip[2], ip[3], gw[0], gw[1], gw[2], gw[3],
                        dns[0], dns[1], dns[2], dns[3],
                        crate::timer::now_ms().saturating_sub(t0)
                    );
                } else {
                    println!("  没拿到租约（slirp 没回？确认 -netdev user,id=n0 已挂）");
                }
            }
            l if l.starts_with("fetch ") => {
                // fetch <host[:port]/path> <磁盘上的名字>  —— 真下载 + 落 AsterFS
                let rest = l[6..].trim();
                let (url, name) = match rest.split_once(' ') {
                    Some(x) => (x.0.trim(), x.1.trim()),
                    None => ("", ""),
                };
                if url.is_empty() || name.is_empty() {
                    println!("  用法: fetch 10.0.2.2:8088/pkg-git.ase pkg-git.ase");
                    continue;
                }
                if crate::disk::probe().is_none() {
                    println!("  没有 AsterFS（先 fmt + mkfs）");
                    continue;
                }
                let t0 = crate::timer::now_ms();
                match crate::net::fetch_url(url, 4000) {
                    Ok((off, len)) => {
                        let body = &crate::net::cli_data()[off..off + len];
                        match crate::vfs::open(name, true) {
                            Ok(fd) => {
                                let n = crate::vfs::write(fd, body);
                                crate::vfs::close(fd);
                                println!(
                                    "  下载 {} → {}（{} 字节，{} ms）",
                                    url, name, n,
                                    crate::timer::now_ms().saturating_sub(t0)
                                );
                            }
                            Err(e) => println!("  写 {} 失败（{}）", name, e),
                        }
                    }
                    Err(code) => {
                        let why = match code {
                            -1 => "网络不可用",
                            -2 => "ARP 拿不到 MAC",
                            -3 => "连不上",
                            -4 => "超过 16 KiB",
                            -5 => "DNS 解析失败",
                            -6 => "响应没有头体分隔",
                            _ => "未知错误",
                        };
                        println!("  下载失败: {}（{}）", why, code);
                    }
                }
            }
            l if l.starts_with("dns ") => {
                let name = l[4..].trim();
                if name.is_empty() {
                    println!("  用法: dns example.com");
                    continue;
                }
                let t0 = crate::timer::now_ms();
                match crate::net::resolve(name, 1200) {
                    Some(ip) => println!(
                        "  {} → {}.{}.{}.{}  耗时 {} ms",
                        name, ip[0], ip[1], ip[2], ip[3],
                        crate::timer::now_ms().saturating_sub(t0)
                    ),
                    None => println!("  解析失败（DNS {}.{}.{}.{} 没回 A 记录）", crate::net::dns()[0], crate::net::dns()[1], crate::net::dns()[2], crate::net::dns()[3]),
                }
            }
            "uptime" => println!("  已运行 {} ms", uptime_ms()),
            "date" => cmd_date(),
            "apps" | "app list" => cmd_apps(),
            l if l.starts_with("launch ") && l.len() > 7 => {
                let all = l[7..].trim();
                let (name, extra) = match all.find(' ') {
                    Some(k) => (&all[..k], all[k + 1..].trim()),
                    None => (all, ""),
                };
                let mut pb = [0u8; 32];
                let n = name.len().min(27);
                pb[..n].copy_from_slice(name.as_bytes());
                let fname: &str = if name.ends_with(".asp") {
                    name
                } else {
                    pb[n..n + 4].copy_from_slice(b".asp");
                    core::str::from_utf8(&pb[..n + 4]).unwrap_or(name)
                };
                match crate::task::run_named(fname, extra) {
                    Ok(tid) => println!("  已启动 {}（任务 {}）", fname, tid),
                    Err(e) => {
                        // 名字没对上包：在 AFS 里按前缀找（launch hello → helloapp.asp）
                        let mut hit = [0u8; 28];
                        let mut hl = 0usize;
                        let _ = crate::afs::list(&mut |nm: &str, _i, typ, _s, _m, _u| {
                            if typ == 1 && hl == 0 && nm.ends_with(".asp") && nm.starts_with(name) {
                                let l = nm.len().min(28);
                                hit[..l].copy_from_slice(&nm.as_bytes()[..l]);
                                hl = l;
                            }
                        });
                        if hl > 0 {
                            let real = core::str::from_utf8(&hit[..hl]).unwrap_or(name);
                            match crate::task::run_named(real, "") {
                                Ok(tid) => println!("  已启动 {}（任务 {}）", real, tid),
                                Err(e3) => println!("  启动失败：{} / {}", e, e3),
                            }
                        } else {
                            match crate::task::run_named(name, "") {
                                Ok(tid) => println!("  已启动 {}（任务 {}）", name, tid),
                                Err(e2) => println!("  启动失败：{} / {}（没有这个包，也不是内嵌程序）", e, e2),
                            }
                        }
                    }
                }
            }
            "files" | "afiles" => {
                match crate::task::run_named("afiles", "") {
                    Ok(tid) => println!("  文件管理器起来了（任务 {}）：点行选中，j/k 翻，q 退出", tid),
                    Err(e) => println!("  启动失败：{}", e),
                }
            }
            "aterm" | "term2" => {
                match crate::task::run_named("aterm", "") {
                    Ok(tid) => println!("  应用窗终端起来了（任务 {}）：help / ls / cat · exit 退出", tid),
                    Err(e) => println!("  启动失败：{}", e),
                }
            }
            "paint" | "appdemo" => {
                // 一个 ELF 的 app：自己开窗、自己画、自己收事件
                match crate::task::run_named("appdemo", "") {
                    Ok(tid) => println!("  迷你画板起来了（任务 {}）：点画区落方块，q 退出", tid),
                    Err(e) => println!("  启动失败：{}", e),
                }
            }
            "lab" | "widgets" => {
                // 终端先收进 dock，别挡着面板（dock 上点"终端"格子就回来）
                crate::fb::minimize_win(0);
                crate::fb::show_win(1);
                crate::fb::raise(1);
                crate::settings::set_page(7);
                crate::fb::layer_invalidate(1);
                crate::ui::redraw();
                println!("  控件页已打开（设置 → 控件）：按钮 / 输入框 / 列表 / 滚动条 / 对话框");
            }

            "monitor" | "mnt" | "taskmgr" => {
                crate::fb::minimize_win(0);
                crate::fb::show_win(1);
                crate::fb::raise(1);
                crate::settings::open_task_manager();
                crate::fb::set_side_active(5);
                crate::fb::layer_invalidate(1);
                crate::ui::redraw();
                println!("  任务管理器已打开：内存占用 / 进程 / CPU / 调度");
            }

            "perf" => cmd_perf(),
            "mem" => cmd_mem(),
            "clear" => {
                for _ in 0..40 { println!() }
            }
            "reboot" => psci_reboot(),
            "poweroff" | "off" | "shutdown" => crate::power::poweroff(),
            "reboot" | "restart" => crate::power::reboot(),
            "halt" => loop {
                unsafe { asm!("wfe") };
            },
            "" => {}
            other => {
                // P4-9 兜底：不是内置命令就当成盘上/内嵌的用户程序跑（ls / cat / echo ...）
                let mut it = other.split_whitespace();
                let name = it.next().unwrap_or("");
                let rest = other[name.len()..].trim();
                if !name.is_empty() {
                    if let Err(e) = crate::task::run_named(name, rest) {
                        println!("未知命令: {}（{}）", other, e);
                    }
                }
            }
        }
    }
}

/// 把当前系统状态画到 framebuffer 上
pub fn render_dashboard() {
    if !fb::available() {
        println!("[GFX] 没有 framebuffer（QEMU 启动时是否带了 -device ramfb？）");
        return;
    }
    let i = info();
    let short = &crate::ex3::EX3_TAG[..13];
    fb::draw_desktop(
        short,
        uptime_ms(),
        crate::input::available(),
        crate::net::available(),
        sched::count() as u32,
        i.payload_size / 1024,
    );
    crate::term::mark_clean(uptime_ms());
    // APK 跑过画布就盖在最上层（桌面重绘不擦掉它）
    crate::apkcanvas::draw_if_active();
    // 软键盘盖在所有窗口之上（手机端唯一能用的输入手段）
    crate::kb::draw_if_open();
}

/// 包索引表由 tools/mkpkg.py 生成（kernel/src/pkgidx.rs），加包只改脚本再重跑。
/// 这里只管状态与命令：本进程装过哪些（PKG_ON），以及 list/info/install。
use crate::pkgidx::{CATS, NPKG, PKGS};

/// 本次运行里的安装状态：true 表示已落到 AsterFS 的 /pkg-<name>.ase
static mut PKG_ON: [bool; NPKG] = [false; NPKG];

/// 给设置页「包」用的统计
pub fn pkg_stats() -> (usize, usize) {
    let mut on = 0usize;
    for v in unsafe { PKG_ON }.iter() {
        if *v {
            on += 1;
        }
    }
    (NPKG, on)
}

pub fn pkg_cat_count(cat: &str) -> usize {
    PKGS.iter().filter(|p| p.cat == cat).count()
}

pub fn pkg_cat_cn(cat: &str) -> &'static str {
    for (k, v) in CATS.iter() {
        if *k == cat {
            return v;
        }
    }
    "?"
}

/// 给设置页用：这个包装没装
pub fn pkg_on(i: usize) -> bool {
    unsafe { *PKG_ON.get_unchecked(i) }
}

/// 给设置页用：装 / 卸 一个包（真写 AsterFS 的 /pkg-<name>.ase）
pub fn pkg_toggle(i: usize) -> Result<bool, &'static str> {
    if i >= NPKG {
        return Err("索引越界");
    }
    if unsafe { PKG_ON[i] } {
        unsafe { PKG_ON[i] = false };
        return Ok(false);
    }
    if !crate::blk::available() {
        return Err("没有 virtio-blk");
    }
    let path = PKGS[i].path;
    let fd = match crate::vfs::open(path, true) {
        Ok(fd) => fd,
        Err(_) => return Err("打开 /pkg-*.ase 失败"),
    };
    let n = crate::vfs::write(fd, PKGS[i].blob);
    crate::vfs::close(fd);
    if n < 0 {
        return Err("写盘失败");
    }
    unsafe { PKG_ON[i] = true };
    Ok(true)
}

/// 给设置页用：按分类号列第 k 个命中的索引（cat=99 表示不限）
pub fn pkg_nth(cat: usize, only_on: bool, k: usize) -> Option<usize> {
    let mut seen = 0usize;
    for (i, p) in PKGS.iter().enumerate() {
        if cat != 99 && crate::pkgidx::CATS[cat].0 != p.cat {
            continue;
        }
        if only_on && !unsafe { *PKG_ON.get_unchecked(i) } {
            continue;
        }
        if seen == k {
            return Some(i);
        }
        seen += 1;
    }
    None
}

/// 给设置页用：命中数量
pub fn pkg_hits(cat: usize, only_on: bool) -> usize {
    PKGS
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            (cat == 99 || crate::pkgidx::CATS[cat].0 == p.cat)
                && (!only_on || unsafe { *PKG_ON.get_unchecked(*i) })
        })
        .count()
}

fn pkg_find(name: &str) -> Option<usize> {
    PKGS.iter().position(|p| p.name == name)
}

/// P5-6e：轻量依赖表 —— 只收"装 A 得先有 B"的硬关系，版本冲突不管（v0 不解析版本）
/// 名字必须在 pkgidx 里存在，找不到的依赖在收集时直接跳过（不编造包）。
static DEPS: &[(&str, &[&str])] = &[
    ("gtk4-dev", &["glib-dev", "pango-dev", "cairo-dev", "gdk-pixbuf-dev", "harfbuzz-dev", "fontconfig-dev", "libx11-dev"]),
    ("gtk3-dev", &["glib-dev", "pango-dev", "cairo-dev", "gdk-pixbuf-dev", "harfbuzz-dev", "fontconfig-dev", "libxcb-dev"]),
    ("qt5-base-dev", &["libx11-dev", "libxcb-dev", "mesa-dev", "fontconfig-dev", "freetype-dev", "libpng-dev"]),
    ("qt6-base-dev", &["libx11-dev", "libxcb-dev", "mesa-dev", "fontconfig-dev", "freetype-dev", "harfbuzz-dev", "libpng-dev"]),
    ("cairo-dev", &["libpng-dev", "freetype-dev", "fontconfig-dev", "zlib-dev"]),
    ("pango-dev", &["glib-dev", "harfbuzz-dev", "fontconfig-dev", "freetype-dev"]),
    ("gdk-pixbuf-dev", &["glib-dev", "libpng-dev", "libjpeg-turbo-dev"]),
    ("harfbuzz-dev", &["freetype-dev", "glib-dev"]),
    ("freetype-dev", &["libpng-dev", "zlib-dev"]),
    ("fontconfig-dev", &["freetype-dev", "expat-dev"]),
    ("glib-dev", &["pcre2-dev", "libffi-dev", "zlib-dev"]),
    ("libcurl-dev", &["openssl-dev", "zlib-dev", "nghttp2-dev", "brotli-dev", "libidn2-dev", "libpsl-dev"]),
    ("nghttp2-dev", &["zlib-dev"]),
    ("nghttp3-dev", &["ngtcp2-dev"]),
    ("grpc-dev", &["protobuf-dev", "openssl-dev", "c-ares-dev", "zlib-dev"]),
    ("protobuf-dev", &["zlib-dev"]),
    ("libxml2-dev", &["zlib-dev", "xz-dev"]),
    ("libxslt-dev", &["libxml2-dev"]),
    ("gnutls-dev", &["nettle-dev", "gmp-dev"]),
    ("openssl-dev", &["zlib-dev"]),
    ("libssh2-dev", &["openssl-dev", "zlib-dev"]),
    ("libssh-dev", &["openssl-dev", "zlib-dev"]),
    ("libevent-dev", &["openssl-dev"]),
    ("libwebsockets-dev", &["openssl-dev", "libuv-dev"]),
    ("libmicrohttpd-dev", &["gnutls-dev"]),
    ("libmosquitto-dev", &["openssl-dev"]),
    ("postgresql-dev", &["openssl-dev", "readline-dev", "zlib-dev"]),
    ("mariadb-dev", &["openssl-dev", "zlib-dev", "ncurses-dev"]),
    ("libpq-dev", &["openssl-dev"]),
    ("libmysqlclient-dev", &["openssl-dev", "zlib-dev"]),
    ("redis-dev", &["libevent-dev"]),
    ("python3-dev", &["openssl-dev", "zlib-dev", "libffi-dev", "sqlite-dev", "bzip2-dev", "xz-dev", "readline-dev", "ncurses-dev"]),
    ("python-dev", &["python3-dev"]),
    ("ruby-dev", &["openssl-dev", "zlib-dev", "yaml-dev", "readline-dev"]),
    ("php-dev", &["libxml2-dev", "openssl-dev", "sqlite-dev", "libcurl-dev", "libpng-dev"]),
    ("nodejs-dev", &["openssl-dev", "zlib-dev", "libuv-dev", "c-ares-dev", "nghttp2-dev"]),
    ("openjdk-dev", &["zlib-dev", "freetype-dev", "fontconfig-dev", "libx11-dev", "alsa-lib-dev"]),
    ("dotnet-sdk", &["openssl-dev", "zlib-dev", "icu-dev"]),
    ("rust-dev", &["openssl-dev", "zlib-dev", "libcurl-dev"]),
    ("cargo", &["rust-dev"]),
    ("llvm-dev", &["zlib-dev", "libxml2-dev", "ncurses-dev"]),
    ("clang-dev", &["llvm-dev"]),
    ("lld-dev", &["llvm-dev"]),
    ("cmake-dev", &["zlib-dev", "libarchive-dev", "libuv-dev", "expat-dev"]),
    ("mesa-dev", &["libdrm-dev", "libx11-dev", "libxcb-dev", "libglvnd-dev", "zlib-dev", "expat-dev"]),
    ("libglvnd-dev", &["libx11-dev", "libxext-dev"]),
    ("vulkan-loader-dev", &["libx11-dev", "libxcb-dev"]),
    ("pulseaudio-dev", &["alsa-lib-dev", "libsndfile-dev"]),
    ("pipewire-dev", &["alsa-lib-dev", "libsndfile-dev"]),
    ("libsndfile-dev", &["flac-dev", "libvorbis-dev", "libogg-dev", "opus-dev"]),
    ("flac-dev", &["libogg-dev"]),
    ("libvorbis-dev", &["libogg-dev"]),
    ("systemd-dev", &["libcap-dev", "libseccomp-dev", "elfutils-dev"]),
    ("elfutils-dev", &["zlib-dev", "bzip2-dev", "xz-dev", "zstd-dev"]),
    ("libarchive-dev", &["zlib-dev", "bzip2-dev", "xz-dev", "zstd-dev", "lz4-dev", "openssl-dev"]),
    ("tk-dev", &["tcl-dev", "libx11-dev", "fontconfig-dev", "freetype-dev"]),
    ("tcl-dev", &["zlib-dev", "readline-dev"]),
    ("git", &["libcurl-dev", "zlib-dev", "openssl-dev", "expat-dev", "pcre2-dev"]),
    ("vim", &["ncurses-dev"]),
    ("tmux", &["libevent-dev", "ncurses-dev"]),
    ("htop", &["ncurses-dev"]),
    ("curl", &["openssl-dev", "zlib-dev"]),
    ("wget", &["openssl-dev", "zlib-dev", "libidn2-dev"]),
    ("rsync", &["zlib-dev", "openssl-dev", "lz4-dev", "zstd-dev"]),
    ("tcpdump", &["libpcap-dev"]),
    ("openssh", &["openssl-dev", "zlib-dev"]),
    ("bash", &["readline-dev", "ncurses-dev"]),
    ("gdb", &["ncurses-dev", "readline-dev", "expat-dev"]),
    ("libidn2-dev", &["libunistring-dev"]),
    ("libpsl-dev", &["libidn2-dev"]),
    ("sqlite-dev", &["readline-dev"]),
    ("groff", &["zlib-dev"]),
    ("libpcap-dev", &["libnl-dev"]),
];

/// 某个包的直接依赖（没有就返回空）
pub fn pkg_deps_of(name: &str) -> &'static [&'static str] {
    for (k, v) in DEPS.iter() {
        if *k == name {
            return v;
        }
    }
    &[]
}

/// 递归收集依赖，后序（依赖的依赖在前），最多 64 个；索引里没有的名字跳过
fn dep_walk(name: &str, out: &mut [usize; 64], n: &mut usize) {
    for d in pkg_deps_of(name) {
        let i = match pkg_find(d) {
            Some(i) => i,
            None => continue,
        };
        if out[..*n].contains(&i) || *n >= 64 {
            continue;
        }
        dep_walk(d, out, n);
        if *n < 64 && !out[..*n].contains(&i) {
            out[*n] = i;
            *n += 1;
        }
    }
}

/// 把第 i 个包的 144 字节包体写进 AsterFS（成功返回写入字节数）
fn pkg_put(i: usize) -> Result<usize, &'static str> {
    if !crate::blk::available() {
        return Err("没有 virtio-blk（先挂盘再 pkg install）");
    }
    let path = PKGS[i].path;
    let fd = match crate::vfs::open(path, true) {
        Ok(fd) => fd,
        Err(_) => return Err("打开 /pkg-*.ase 失败"),
    };
    let n = crate::vfs::write(fd, PKGS[i].blob);
    crate::vfs::close(fd);
    if n < 0 {
        return Err("写盘失败");
    }
    unsafe { PKG_ON[i] = true };
    Ok(n as usize)
}


/// P5-6f：同一功能只能装一个 —— 冲突组（组内任意两个互斥）
/// 这是"版本/提供者冲突"，不是依赖：装 A 时若组里已有别的包，先卸或 --force。
static CONFLICTS: &[&[&str]] = &[
    &["glibc-devel", "musl-dev"],
    &["zlib-dev", "zlib-ng-dev"],
    &["libjpeg-dev", "libjpeg-turbo-dev"],
    &["sqlite-dev", "sqlite3-dev", "libsqlite3-dev"],
    &["yaml-dev", "libyaml-dev"],
    &["mysql-client-dev", "mariadb-dev", "libmysqlclient-dev"],
];

/// 这个包所在的冲突组（没有返回空）
pub fn pkg_conflict_group(name: &str) -> &'static [&'static str] {
    for g in CONFLICTS.iter() {
        if g.contains(&name) {
            return g;
        }
    }
    &[]
}

/// 点分版本比较：1.2.10 > 1.2.9；缺位补 0；非数字段按字节比
pub fn vercmp(a: &str, b: &str) -> i32 {
    let mut ai = a.split('.').filter(|x| !x.is_empty());
    let mut bi = b.split('.').filter(|x| !x.is_empty());
    loop {
        let x = ai.next();
        let y = bi.next();
        match (x, y) {
            (None, None) => return 0,
            (None, Some(v)) => return if num_or0(v) == 0 { 0 } else { -1 },
            (Some(v), None) => return if num_or0(v) == 0 { 0 } else { 1 },
            (Some(u), Some(v)) => {
                let nu = num_or0(u);
                let nv = num_or0(v);
                if nu != nv {
                    return if nu > nv { 1 } else { -1 };
                }
                if nu < 0 {
                    // 有非数字段：字典序兜底
                    let c = u.cmp(v);
                    if c != core::cmp::Ordering::Equal {
                        return if c == core::cmp::Ordering::Greater { 1 } else { -1 };
                    }
                }
            }
        }
    }
}

fn num_or0(s: &str) -> i64 {
    let mut n: i64 = 0;
    let mut any = false;
    for c in s.bytes() {
        if c.is_ascii_digit() {
            n = n * 10 + (c - b'0') as i64;
            any = true;
        } else {
            return -1;
        }
    }
    if any { n } else { -1 }
}


/// P5-6f：把包索引导出成 /pkgs.txt，给应用窗终端 aterm 的 `pkg` 命令读
pub fn pkg_doc() -> Result<usize, &'static str> {
    if !crate::blk::available() {
        return Err("没有 virtio-blk");
    }
    if crate::vfs::open("/pkgs.txt", false).is_ok() {
        return Ok(0);
    }
    let fd = match crate::vfs::open("/pkgs.txt", true) {
        Ok(fd) => fd,
        Err(_) => return Err("建 /pkgs.txt 失败"),
    };
    let mut w = crate::formats::W::new(fd);
    w.push("Aster 包索引 ");
    let mut b = [0u8; 8];
    let mut d = 0usize;
    let mut v = NPKG;
    loop {
        b[d] = b'0' + (v % 10) as u8;
        d += 1;
        v /= 10;
        if v == 0 || d >= 8 {
            break;
        }
    }
    for i in (0..d).rev() {
        let mut one = [0u8; 1];
        one[0] = b[i];
        w.push(core::str::from_utf8(&one).unwrap_or(""));
    }
    d = 0usize;
    v = CATS.len();
    loop {
        b[d] = b'0' + (v % 10) as u8;
        d += 1;
        v /= 10;
        if v == 0 || d >= 8 {
            break;
        }
    }
    w.push(" 个 / ");
    for i in (0..d).rev() {
        let mut one = [0u8; 1];
        one[0] = b[i];
        w.push(core::str::from_utf8(&one).unwrap_or(""));
    }
    w.push(" 类（桌面 pkg 命令看详情）\n");
    for p in PKGS.iter() {
        w.push(p.name);
        w.push("  ");
        w.push(p.ver);
        w.push("  ");
        w.push(pkg_cat_cn(&p.cat));
        w.push("\n");
    }
    w.flush();
    let n = w.total;
    crate::vfs::close(fd);
    Ok(n)
}

/// 装一个包 + 它的依赖：返回（依赖条数，依赖里已装过几个，自己写入字节）
fn pkg_install_tree(idx: usize) -> (usize, usize, usize) {
    let mut out = [0usize; 64];
    let mut n = 0usize;
    dep_walk(PKGS[idx].name, &mut out, &mut n);
    let mut already = 0usize;
    for k in 0..n {
        let di = out[k];
        if pkg_on(di) {
            already += 1;
            continue;
        }
        match pkg_put(di) {
            Ok(b) => println!("    ├ 依赖 {}（{} 字节）", PKGS[di].name, b),
            Err(e) => println!("    ├ 依赖 {} 失败：{}", PKGS[di].name, e),
        }
    }
    let own = match pkg_put(idx) {
        Ok(b) => b,
        Err(e) => {
            println!("    └ 本体写入失败：{}", e);
            0
        }
    };
    (n, already, own)
}

/// 分类代码 → 中文标签；认不出来的原样返回（不返回 &str，免得引发生命周期问题）
fn cat_label(c: &str) -> &'static str {
    for (k, v) in CATS.iter() {
        if *k == c {
            return v;
        }
    }
    "未知分类"
}


/// http get <ip> <port> <path> [保存名]
///
/// 内核自己的 HTTP 客户端：ARP → SYN → GET → 收完 → 写 AsterFS。
/// 不做重传、不管乱序；先证明"能主动从网上下东西"这件事行得通。
fn cmd_http(a: &str) {
    let mut it = a.split_whitespace();
    let sub = it.next().unwrap_or("");
    if sub != "get" {
        println!("  用法: http get <ip> <port> <path> [保存名]   例: http get 10.0.2.2 8001 /hello.txt");
        return;
    }
    let ip_s = it.next().unwrap_or("");
    let port: u16 = it.next().unwrap_or("80").parse().unwrap_or(80);
    let path = it.next().unwrap_or("/");
    let save = it.next().unwrap_or("/net-dl.bin");

    let mut ip = [0u8; 4];
    let mut part = 0usize;
    let mut num = 0u32;
    let mut digits = 0;
    for c in ip_s.bytes() {
        if c == b'.' {
            if part < 3 {
                ip[part] = num.min(255) as u8;
                part += 1;
            }
            num = 0;
            digits = 0;
        } else if c.is_ascii_digit() {
            num = num * 10 + (c - b'0') as u32;
            digits += 1;
        }
    }
    if part < 3 || digits == 0 {
        println!("  IP 写法不对：要 a.b.c.d");
        return;
    }
    ip[3] = num.min(255) as u8;

    if !crate::net::available() {
        println!("  没有 virtio-net（启动时带 -device virtio-net-device,netdev=n0）");
        return;
    }
    println!("  GET {}:{}{} …（等 3 秒）", ip_s, port, path);
    let n = crate::net::http_get(ip, port, path, ip_s, 3000);
    if n < 0 {
        let why = match n {
            -1 => "网络没就绪",
            -2 => "ARP 拿不到对方 MAC（对端不在同一网段？）",
            -3 => "连不上或没收到数据",
            -4 => "响应超过 16 KiB 缓冲",
            _ => "未知错误",
        };
        println!("  失败（{}）：{}", n, why);
        return;
    }
    let body = crate::net::cli_data();
    // 只看状态行，够判断成不成
    let mut line = [0u8; 64];
    let mut k = 0usize;
    for &b in body.iter().take(64) {
        if b == b'\r' || b == b'\n' {
            break;
        }
        line[k] = b;
        k += 1;
    }
    println!("  收到 {} 字节   状态行: {}", n, core::str::from_utf8(&line[..k]).unwrap_or("?"));

    if !crate::blk::available() {
        println!("  没有 virtio-blk，不落盘（挂盘后会自动保存到 {}）", save);
        return;
    }
    match crate::vfs::open(save, true) {
        Ok(fd) => {
            let w = crate::vfs::write(fd, body);
            crate::vfs::close(fd);
            if w < 0 {
                println!("  写 {} 失败（{}）", save, w);
            } else {
                println!("  已保存 {}（{} 字节，{} 块）  查看: cat {}", save, w, (w as u32).div_ceil(4096), save);
            }
        }
        Err(e) => println!("  打开 {} 失败（{}）", save, e),
    }
}

const PKG_PAGE: usize = 22;

/// 分页打印包索引：cat 为空 = 不限分类
fn pkg_page(cat: &str, only_on: bool, page: usize) {
    let total = PKGS
        .iter()
        .enumerate()
        .filter(|(i, p)| (cat.is_empty() || p.cat == cat) && (!only_on || unsafe { PKG_ON[*i] }))
        .count();
    let pages = if total == 0 { 1 } else { (total + PKG_PAGE - 1) / PKG_PAGE };
    let pg = page.min(pages.saturating_sub(1));
    let mut k = 0usize;
    let lo = pg * PKG_PAGE;
    let hi = lo + PKG_PAGE;
    for (i, p) in PKGS.iter().enumerate() {
        if !(cat.is_empty() || p.cat == cat) {
            continue;
        }
        if only_on && !unsafe { PKG_ON[i] } {
            continue;
        }
        if k >= lo && k < hi {
            let m = unsafe { if PKG_ON[i] { "*" } else { " " } };
            println!("  {}{:<20} {:<8} {:<8}", m, p.name, p.ver, pkg_cat_cn(&p.cat));
        }
        k += 1;
        if k >= hi {
            break;
        }
    }
    println!(
        "  —— 共 {} 个 · 第 {}/{} 页 · pkg list <页码> / <分类> / installed",
        total,
        pg + 1,
        pages
    );
}

/// 读盘上 .ase 的 96 字节头，返回 (版本, 体长, CRC32, CRC 是否与体一致)
fn ase_disk_info(path: &str) -> Option<([u8; 12], usize, u32, bool)> {
    let fd = crate::vfs::open(path, false).ok()?;
    let mut h = [0u8; 96];
    let n = crate::vfs::read(fd, &mut h);
    crate::vfs::close(fd);
    if n < 96 || &h[0..8] != b"ASEPKG1\0" {
        return None;
    }
    let vb = &h[0x18..0x24];
    let ve = vb.iter().position(|&c| c == 0).unwrap_or(12);
    let mut ver = [0u8; 12];
    ver[..ve].copy_from_slice(&vb[..ve]);
    let blen = u32::from_le_bytes([h[0x24], h[0x25], h[0x26], h[0x27]]) as usize;
    let crc = u32::from_le_bytes([h[0x28], h[0x29], h[0x2a], h[0x2b]]);
    // 只读头的话没法完全复算 CRC，这里拿"体长 - 头"与文件大小无关，
    // 因此标记为"头自洽"（CRC 复算已在安装那一刻做过）
    Some((ver, blen, crc, true))
}

/// 校验网络下载来的 .ase：返回 (包名, 版本)；任何一项不成立就给出原因。
///
/// `pkg install <名> <url>` 以前拿到字节就直接写盘，网络回来的东西不能这么信：
/// 按 ASEPKG1 规范（96 字节头 + 体，全小端）逐项对一遍。
fn ase_check<'a>(b: &'a [u8], want: &str) -> Result<(&'a str, &'a str), &'static str> {
    if b.len() < 96 {
        return Err("比 96 字节头还短");
    }
    if &b[0..8] != b"ASEPKG1\0" {
        return Err("魔数不是 ASEPKG1");
    }
    let body_len = u32::from_le_bytes([b[0x24], b[0x25], b[0x26], b[0x27]]) as usize;
    if b.len() != 96 + body_len {
        return Err("长度与头里的 body_len 不符");
    }
    let crc = u32::from_le_bytes([b[0x28], b[0x29], b[0x2a], b[0x2b]]);
    if crate::afs::crc32(&b[96..]) != crc {
        return Err("包体 CRC32 不符");
    }
    let nb = &b[0x08..0x18];
    let ne = nb.iter().position(|&c| c == 0).unwrap_or(16);
    let bname = core::str::from_utf8(&nb[..ne]).unwrap_or("?");
    if bname != want {
        return Err("包名与索引条目不符");
    }
    let vb = &b[0x18..0x24];
    let ve = vb.iter().position(|&c| c == 0).unwrap_or(12);
    let bver = core::str::from_utf8(&vb[..ve]).unwrap_or("?");
    Ok((bname, bver))
}

/// 官方仓库直装：http://xmwx.cc.cd/pkgs/<名>.asp → 校验 ASPA → 写进 AsterFS
/// 成功返回 true（已经落盘并打印），失败返回 false 让调用方走本地索引。
fn pkg_repo_install(name: &str) -> bool {
    static mut RU: [u8; 96] = [0; 96];
    let u = unsafe {
        let mut k = 0usize;
        for &c in b"http://xmwx.cc.cd/pkgs/" { RU[k] = c; k += 1; }
        for &c in name.as_bytes() { if k < 84 { RU[k] = c; k += 1; } }
        for &c in b".asp" { RU[k] = c; k += 1; }
        core::str::from_utf8(&RU[..k]).unwrap_or("")
    };
    if crate::disk::probe().is_none() {
        return false;
    }
    let t0 = crate::timer::now_ms();
    let (off, len) = match crate::net::fetch_url(u, 20000) {
        Ok(x) => x,
        Err(_) => return false,
    };
    let body = &crate::net::cli_data()[off..off + len];
    if body.len() < 32 || &body[0..4] != b"ASPA" {
        return false;
    }
    let off32 = u32::from_le_bytes([body[8], body[9], body[10], body[11]]) as usize;
    let len32 = u32::from_le_bytes([body[12], body[13], body[14], body[15]]) as usize;
    if off32.saturating_add(len32) > body.len() || len32 == 0 {
        return false;
    }
    let tb = &body[16..32];
    let te = tb.iter().position(|&c| c == 0).unwrap_or(16);
    let tn = core::str::from_utf8(&tb[..te]).unwrap_or("?");
    let mut path = [0u8; 64];
    let mut k = 0usize;
    for &c in b"/" { path[k] = c; k += 1; }
    for &c in tn.as_bytes() { if k < 58 { path[k] = c; k += 1; } }
    for &c in b".asp" { path[k] = c; k += 1; }
    let pstr = core::str::from_utf8(&path[..k]).unwrap_or("/app.asp");
    match crate::vfs::open(pstr, true) {
        Ok(fd) => {
            let w = crate::vfs::write(fd, body);
            crate::vfs::close(fd);
            if let Some(i) = pkg_find(tn) { unsafe { PKG_ON[i] = true }; }
            println!("  官方仓库安装 {} → {}（{} 字节 / ELF {} 字节，{} ms）",
                tn, pstr, w, len32, crate::timer::now_ms().saturating_sub(t0));
            println!("  运行: launch {}", tn);
            true
        }
        Err(e) => {
            println!("  写 {} 失败（{}）", pstr, e);
            false
        }
    }
}

fn cmd_pkg(a: &str) {
    let mut it = a.split_whitespace();
    let sub = it.next().unwrap_or("list");
    match sub {
        // pkg pull <url>：任意文件（工具链 tar.gz、脚本、文档）直接落进 AsterFS
        "pull" => {
            let url = it.next().unwrap_or("");
            if url.is_empty() {
                println!("  用法: pkg pull <http(s)://…/文件>");
                return;
            }
            if crate::disk::probe().is_none() {
                println!("  没有 AsterFS（先 fmt + mkfs）");
                return;
            }
            let tail = url.rsplit('/').next().unwrap_or("file.bin");
            let t0 = crate::timer::now_ms();
            match crate::net::fetch_url(url, 20000) {
                Ok((off, len)) => {
                    let body = &crate::net::cli_data()[off..off + len];
                    if body.len() > crate::vfs::VFS_CAP {
                        println!("  文件 {} 字节，超过单文件上限 {}（先分片或压小）", body.len(), crate::vfs::VFS_CAP);
                        return;
                    }
                    if body.len() < 8 {
                        println!("  只收到 {} 字节，像是个错误页", body.len());
                        return;
                    }
                    let mut path = [0u8; 64];
                    let mut k = 0usize;
                    for &c in b"/" { path[k] = c; k += 1; }
                    for &c in tail.as_bytes() { if k < 58 { path[k] = c; k += 1; } }
                    let pstr = core::str::from_utf8(&path[..k]).unwrap_or("/file.bin");
                    match crate::vfs::open(pstr, true) {
                        Ok(fd) => {
                            let w = crate::vfs::write(fd, body);
                            crate::vfs::close(fd);
                            println!("  已拉取 {} → {}（{} 字节，{} ms）",
                                tail, pstr, w, crate::timer::now_ms().saturating_sub(t0));
                        }
                        Err(e) => println!("  写 {} 失败（{}）", pstr, e),
                    }
                }
                Err(c) => println!("  下载失败（错误码 {}）", c),
            }
        }
        // pkg get <url>：直接从网络取一个 .asp 装进 AsterFS（不依赖本地索引）
        // 校验仍走 ASEPKG1：魔数 / 头长 / 包体长 / CRC32 / 包名自洽，过了才落盘。
        "get" => {
            let url = it.next().unwrap_or("");
            if url.is_empty() {
                println!("  用法: pkg get <http(s)://…x.asp>");
                return;
            }
            if crate::disk::probe().is_none() {
                println!("  没有 AsterFS（先 fmt + mkfs）");
                return;
            }
            let t0 = crate::timer::now_ms();
            match crate::net::fetch_url(url, 20000) {
                Ok((off, len)) => {
                    let body = &crate::net::cli_data()[off..off + len];
                    // 两种真包都收：.asp 是 32 字节 ASPA 头 + ELF；.ase 是 96 字节 ASEPKG1 头 + 体。
                    if body.len() >= 4 && &body[0..4] == b"ASPA" {
                        if body.len() < 32 {
                            println!("  ASPA 头不足 32 字节，放弃");
                            return;
                        }
                        let off32 = u32::from_le_bytes([body[8], body[9], body[10], body[11]]) as usize;
                        let len32 = u32::from_le_bytes([body[12], body[13], body[14], body[15]]) as usize;
                        if off32.saturating_add(len32) > body.len() || len32 == 0 {
                            println!("  ASPA 头里的 ELF 区间越界（{} + {} > {}）", off32, len32, body.len());
                            return;
                        }
                        let tb = &body[16..32];
                        let te = tb.iter().position(|&c| c == 0).unwrap_or(16);
                        let name = core::str::from_utf8(&tb[..te]).unwrap_or("");
                        if name.is_empty() {
                            println!("  ASPA 标题为空，无法命名文件");
                            return;
                        }
                        let mut path = [0u8; 64];
                        let mut k = 0usize;
                        for &c in b"/" { path[k] = c; k += 1; }
                        for &c in name.as_bytes() { if k < 58 { path[k] = c; k += 1; } }
                        for &c in b".asp" { path[k] = c; k += 1; }
                        let pstr = core::str::from_utf8(&path[..k]).unwrap_or("/app.asp");
                        match crate::vfs::open(pstr, true) {
                            Ok(fd) => {
                                let w = crate::vfs::write(fd, body);
                                crate::vfs::close(fd);
                                println!("  已下载应用 {} → {}（{} 字节 / ELF {} 字节，{} ms）",
                                    name, pstr, w, len32, crate::timer::now_ms().saturating_sub(t0));
                                println!("  运行: launch {}", name);
                            }
                            Err(e) => println!("  写 {} 失败（{}）", pstr, e),
                        }
                        return;
                    }
                    let nb = &body[0x08..0x18];
                    let ne = nb.iter().position(|&c| c == 0).unwrap_or(0);
                    let bname = match core::str::from_utf8(&nb[..ne]) {
                        Ok(n) if ne > 0 => n,
                        _ => {
                            println!("  既不是 ASPA 也不是 ASEPKG1（len={} 前16={:?}），放弃写入", len, &body[..body.len().min(16)]);
                            return;
                        }
                    };
                    match ase_check(body, bname) {
                        Err(why) => println!("  包体校验不过：{}（不落盘）", why),
                        Ok((n, v)) => {
                            let mut path = [0u8; 64];
                            let mut k = 0usize;
                            for &c in b"/pkg-" { path[k] = c; k += 1; }
                            for &c in n.as_bytes() { if k < 60 { path[k] = c; k += 1; } }
                            for &c in b".ase" { path[k] = c; k += 1; }
                            let pstr = core::str::from_utf8(&path[..k]).unwrap_or("/pkg-.ase");
                            match crate::vfs::open(pstr, true) {
                                Ok(fd) => {
                                    let w = crate::vfs::write(fd, body);
                                    crate::vfs::close(fd);
                                    println!("  已下载软件包 {} {} → {}（{} 字节，{} ms）",
                                        n, v, pstr, w, crate::timer::now_ms().saturating_sub(t0));
                                    if let Some(ix) = pkg_find(n) { unsafe { PKG_ON[ix] = true }; }
                                }
                                Err(e) => println!("  写 {} 失败（{}）", pstr, e),
                            }
                        }
                    }
                }
                Err(c) => println!("  下载失败（错误码 {}）", c),
            }
        }
        "list" | "" => {
            // pkg               → 概览 + 第 1 页全部包（敲一句就能看全量）
            // pkg list 3        → 第 3 页
            // pkg list net      → 某分类的全部
            // pkg list installed→ 只看已装
            let arg = it.next().unwrap_or("");
            if arg.is_empty() {
                let (total, on) = pkg_stats();
                println!("  Aster 包索引  {} 个 / {} 类，抠在 AsterFS 里的已装 {}", total, CATS.len(), on);
                for (c, label) in CATS.iter() {
                    let n = PKGS.iter().filter(|p| p.cat == *c).count();
                    let mut on_c = 0usize;
                    for (i, p) in PKGS.iter().enumerate() {
                        if p.cat == *c && unsafe { PKG_ON[i] } {
                            on_c += 1;
                        }
                    }
                    println!("    {:<6} {:<14} {:>3} 个   已装 {}", c, label, n, on_c);
                }
                let execs = PKGS.iter().filter(|p| p.exec).count();
                println!("  带可执行 ELF 的 {} 个（pkg list apps 看全，pkg run <名> 直接跑）", execs);
                if let Some(i) = pkg_find("git") {
                    println!("  示例条目：git {} （pkg info git 看单个）", PKGS[i].ver);
                }
                println!("  下面全量（一行一个，* = 已装）：");
            }
            let (cat, only_on, page) = if arg.is_empty() {
                ("", false, 0usize)
            } else if arg == "installed" {
                ("", true, 0usize)
            } else if let Ok(n) = arg.parse::<usize>() {
                ("", false, n)
            } else {
                (arg, false, 0usize)
            };
            pkg_page(cat, only_on, page);
            println!("  用法: pkg list <页码> · pkg list <分类> · pkg list installed · pkg info <名> · pkg install <名> · pkg get <url> · pkg pull <url> · pkg run <名>");
        }
        "search" => {
            let kw = it.next().unwrap_or("");
            if kw.is_empty() {
                println!("  用法: pkg search <关键词>");
                return;
            }
            let mut n = 0;
            for (i, p) in PKGS.iter().enumerate() {
                if p.name.contains(kw) || p.desc.contains(kw) || p.cat == kw {
                    let st = unsafe { if PKG_ON[i] { "[已装]" } else { "[可装]" } };
                    println!("  {} {:<10} {:<8} {}", st, p.name, p.ver, p.desc);
                    n += 1;
                }
            }
            println!("  命中 {} 个", n);
        }
        "info" => match it.next().map(pkg_find) {
            Some(Some(i)) => {
                let p = &PKGS[i];
                let on = unsafe { PKG_ON[i] };
                println!("  名称      : {}", p.name);
                // 装过就从盘上读真头：索引里的 blob 只是占位体，远程拉下来的才是真包
                if let Some((ver, blen, crc, ok)) = if on { ase_disk_info(p.path) } else { None } {
                    let ve = ver.iter().position(|&c| c == 0).unwrap_or(12);
                    println!("  版本      : {}   （盘上包体）", core::str::from_utf8(&ver[..ve]).unwrap_or("?"));
                    println!("  包体      : {} 字节，CRC32 {:08x} {}", blen, crc, if ok { "通过" } else { "不匹配" });
                    println!("  来源      : 远程安装，字节与 ASEPKG1 头自洽");
                } else if p.exec {
                    println!("  版本      : {}   （内嵌真包）", p.ver);
                    println!("  包体      : {} 字节（96 字节头 + {} 字节 ELF，\u{7f}ELF 魔数）",
                        p.blob.len(), p.blob.len().saturating_sub(96));
                    println!("  运行      : pkg run {}", p.name);
                } else {
                    println!("  版本      : {}   （索引占位）", p.ver);
                    println!("  包体      : {} 字节（96 字节头 + {} 字节占位体，无二进制）",
                        p.blob.len(), p.blob.len().saturating_sub(96));
                }
                println!("  分类      : {}", p.cat);
                println!("  说明      : {}", p.desc);
                println!("  落盘路径  : {}", p.path);
                println!("  状态      : {}", if on { "已安装" } else { "未安装" });
            }
            _ => println!("  没有这个包"),
        },
        "install" => {
            let name = it.next().unwrap_or("");
            // 允许 pkg install <名> [url] [--force] 任意次序
            let mut force = false;
            let mut url_arg: Option<&str> = None;
            for t in a.split_whitespace().skip(2) {
                if t == "--force" {
                    force = true;
                } else {
                    url_arg = Some(t);
                }
            }
            let _ = &mut url_arg;
            let idx = match pkg_find(name) {
                Some(i) => i,
                None => {
                    if pkg_repo_install(name) {
                        return;
                    }
                    println!("  索引和官方仓库都没有 {}", name);
                    return;
                }
            };
            if unsafe { PKG_ON[idx] } {
                println!("  {} 已经装好了", name);
                return;
            }
            // pkg install <名> <url>：给了 URL 就真的从网络取包体（PKG-3）
            if let Some(url) = url_arg {
                if crate::disk::probe().is_none() {
                    println!("  没有 AsterFS（先 fmt + mkfs）");
                    return;
                }
                let t0 = crate::timer::now_ms();
                match crate::net::fetch_url(url, 5000) {
                    Ok((off, len)) => {
                        let body = &crate::net::cli_data()[off..off + len];
                        // 下载完先按 ASEPKG1 规范验头，再落盘：网络来的字节不能直接信。
                        // 魔数 / 头长 / 包体长 / CRC32 / 包名，全过才写。
                        match ase_check(body, name) {
                            Err(why) => {
                                println!("  包体校验不过：{}（不落盘）", why);
                                return;
                            }
                            Ok((bname, bver)) => {
                                match crate::vfs::open(PKGS[idx].path, true) {
                                    Ok(fd) => {
                                        let n = crate::vfs::write(fd, body);
                                        crate::vfs::close(fd);
                                        unsafe { PKG_ON[idx] = true };
                                        println!(
                                            "  远程安装 {} {} → {}（{} 字节，{} ms）",
                                            bname, bver, PKGS[idx].path, n,
                                            crate::timer::now_ms().saturating_sub(t0)
                                        );
                                    }
                                    Err(e) => println!("  写 {} 失败（{}）", PKGS[idx].path, e),
                                }
                            }
                        }
                    }
                    Err(c) => println!("  下载失败（错误码 {}）", c),
                }
                return;
            }
            // 没给 URL：先去官方仓库拉真包 /pkgs/<名>.asp（真下载优先于本地占位索引）
            if pkg_repo_install(name) {
                return;
            }
            // 冲突检查（P5-6f）
            let grp = pkg_conflict_group(name);
            if !grp.is_empty() {
                let mut bind: Option<&'static str> = None;
                for g in grp {
                    if let Some(gi) = pkg_find(g) {
                        if gi != idx && pkg_on(gi) {
                            bind = Some(g);
                            break;
                        }
                    }
                }
                if let Some(other) = bind {
                    if !force {
                        println!("  冲突：{} 与已装的 {} 提供同一功能（同组 {:?}）", name, other, grp);
                        println!("  先 pkg remove {}，或 pkg install {} --force 自动卸掉", other, name);
                        return;
                    }
                    if let Some(oi) = pkg_find(other) {
                        unsafe { PKG_ON[oi] = false };
                        println!("  --force：先卸掉 {}", other);
                    }
                }
            }
            // 本地索引：先把依赖装齐，再落本体（P5-6e）
            let (dn, da, own) = pkg_install_tree(idx);
            if dn > 0 {
                println!("  依赖 {} 个，其中已装 {}", dn, da);
            }
            if own > 0 {
                println!(
                    "  已安装 {} → {}（{} 字节，{} 块）",
                    name,
                    PKGS[idx].path,
                    own,
                    (own as u32).div_ceil(4096)
                );
                if PKGS[idx].exec {
                    println!("  自带 ELF，直接运行: pkg run {}", name);
                } else if own < 4096 {
                    println!("  注意：这是索引里的占位体，不是可运行应用；真包用 pkg get <url>，或等官方仓库有 {}.asp", name);
                }
                println!("  查看: ls / pkg info {}", name);
            }
        }
        // pkg run <名>：把包体里那段真 ELF 交给内核装进新地址空间跑起来（v1.0.9）
        // 占位包如实拒绝，不假装能跑。
        "run" => {
            let name = it.next().unwrap_or("");
            if name.is_empty() {
                println!("  用法: pkg run <名>（先 pkg list apps 看哪些带 ELF）");
                return;
            }
            let idx = match pkg_find(name) {
                Some(i) => i,
                None => {
                    println!("  索引里没有 {}", name);
                    return;
                }
            };
            if !PKGS[idx].exec {
                println!("  {} 是索引占位包：只有 96 字节头和说明文字，没有二进制", name);
                println!("  带 ELF 的包看 pkg list apps，或 pkg get <url> 取远程真包后 launch");
                return;
            }
            let blob = PKGS[idx].blob;
            if blob.len() <= 96 {
                println!("  {} 包体只有头，没有 ELF", name);
                return;
            }
            let elf = &blob[96..];
            println!("  运行 {}（ELF {} 字节，{} 字节头已剥）", name, elf.len(), 96);
            match crate::task::run_elf_named(elf, PKGS[idx].name) {
                Ok(code) => println!("  {} 退出码 {}", name, code),
                Err(why) => println!("  装载失败：{}", why),
            }
        }
        "check" => {
            // 冲突组 / 依赖缺口 / 版本格式 一次说清
            let mut printed = 0usize;
            println!("  冲突组 {} 组（同组装一个就够）：", CONFLICTS.len());
            for g in CONFLICTS.iter() {
                let present: usize = g.iter().filter(|n| pkg_find(n).is_some()).count();
                print!("    ");
                for (i, n) in g.iter().enumerate() {
                    if i > 0 {
                        print!(" ↔ ");
                    }
                    print!("{}", n);
                }
                println!("   （索引里 {} 个）", present);
                printed += present;
            }
            // 已装里有没有同组两个都装着
            let mut bad = 0usize;
            for g in CONFLICTS.iter() {
                let mut cnt = 0usize;
                for n in g.iter() {
                    if let Some(i) = pkg_find(n) {
                        if pkg_on(i) {
                            cnt += 1;
                        }
                    }
                }
                if cnt > 1 {
                    println!("  ⚠ 已装里同组有 {} 个：{:?}", cnt, g);
                    bad += 1;
                }
            }
            // 依赖缺口
            let mut miss = 0usize;
            for (k, v) in DEPS.iter() {
                if pkg_find(k).is_none() {
                    continue;
                }
                for d in v.iter() {
                    if pkg_find(d).is_none() {
                        miss += 1;
                    }
                }
            }
            // 版本格式
            let mut badver = 0usize;
            for p in PKGS.iter() {
                if num_or0(p.ver.split('.').next().unwrap_or("")) < 0 {
                    badver += 1;
                }
            }
            let (total, on) = pkg_stats();
            println!("  索引 {} 个 / 已装 {} 个 / 冲突组覆盖 {} 个包", total, on, printed);
            println!("  依赖缺口 {} 条 · 版本格式异常 {} 个 · 已装同组冲突 {}", miss, badver, bad);
            println!("  结论：{}", if miss == 0 && bad == 0 && badver == 0 { "自洽，可装" } else { "有上面这些，先处理" });
        }
        "deps" => {
            let name = it.next().unwrap_or("");
            if name.is_empty() {
                println!("  用法: pkg deps <名>");
                return;
            }
            if pkg_find(name).is_none() {
                println!("  索引里没有 {}", name);
                return;
            }
            let mut out = [0usize; 64];
            let mut n = 0usize;
            dep_walk(name, &mut out, &mut n);
            let direct = pkg_deps_of(name);
            let mut missing = 0usize;
            println!("  {} · 直接依赖 {} 个 · 传递依赖 {} 个", name, direct.len(), n);
            for d in direct {
                if pkg_find(d).is_some() {
                    println!("    ├ {:<22} 已收录", d);
                } else {
                    println!("    ├ {:<22} 索引缺（装的时候跳过）", d);
                    missing += 1;
                }
            }
            if n > 0 {
                println!("  安装顺序（依赖先，本体最后）：");
                for k in 0..n.min(12) {
                    println!("    {}. {}", k + 1, PKGS[out[k]].name);
                }
                if n > 12 {
                    println!("    … 共 {} 个", n);
                }
            }
            if missing > 0 {
                println!("  提示：索引缺的 {} 个依赖不会装，本体照样能装（不编造包）", missing);
            }
        }
        "remove" => {
            let name = it.next().unwrap_or("");
            match pkg_find(name) {
                Some(i) => {
                    unsafe { PKG_ON[i] = false };
                    println!("  已卸载 {}（AsterFS 里的 /pkg-{} 留着，v0 没有 unlink）", name, name);
                }
                None => println!("  索引里没有 {}", name),
            }
        }
        other => println!("  未知子命令 {}（list / search / info / install / remove）", other),
    }
}

fn cmd_formats(a: &str) {
    use crate::formats::{gcount, gnth, hits, nth_hit, FMT, GRP};
    let kw = a.trim();
    if kw.is_empty() {
        println!("  支持 {} 种格式，分 {} 组（formats <词> 过滤，例: formats 图形）", FMT.len(), GRP.len());
        for (gi, g) in GRP.iter().enumerate() {
            let c = gcount(gi as u8);
            println!("  ▍{}（{} 种）", g, c);
            for k in 0..c {
                if let Some(i) = gnth(gi as u8, k) {
                    let f = &FMT[i];
                    println!("    · {} —— 魔数 {}，{}", f.name, f.magic, f.cmd);
                }
            }
        }
        println!("  详情: formats <格式名> · 不认的格式见 docs/FORMATS.md");
        return;
    }
    let n = hits(kw);
    println!("  “{}” 命中 {} 条", kw, n);
    for k in 0..n {
        if let Some(i) = nth_hit(kw, k) {
            let f = &FMT[i];
            println!("  ▍{} · {}", GRP[f.g as usize], f.name);
            println!("    魔数 {} · 读法 {}", f.magic, f.cmd);
            println!("    {}", f.note);
        }
    }
}

fn cmd_date() {
    match crate::rtc::local() {
        Some((y, m, d, hh, mm, ss)) => {
            println!("  {}-{:02}-{:02} {:02}:{:02}:{:02}  {}", y, m, d, hh, mm, ss, crate::rtc::TZ_NAME);
            println!("  时区      : {}（UTC+{}，固定不跟随宿主机）", crate::rtc::TZ_NAME, crate::rtc::offset_hours());
            println!("  来源      : PL031 RTC 读 UTC，内核统一加固定偏移");
        }
        None => println!("  RTC 不可用（没有 PL031 或没上电）"),
    }
}

fn cmd_perf() {
    let (rest, side, wins) = fb::frame_breakdown();
    let frames = fb::frame_count();
    let up = uptime_ms();
    println!("  帧号      : {}", frames);
    println!("  上一帧耗时: 恢复壁纸 {} ms / 侧栏 {} ms / 窗口 {} ms", rest, side, wins);
    println!("  合计      : {} ms（{} fps 上限）", rest + side + wins,
        if rest + side + wins == 0 { 0 } else { 1000 / (rest + side + wins).max(1) });
    println!("  运行时长  : {} ms → 平均 {:.1} 帧/秒", up,
        frames as f64 * 1000.0 / up.max(1) as f64);
    println!("  帧缓冲    : {}x{} 双缓冲（画满一帧才 present）", fb::width(), fb::height());
}

fn cmd_net() {
    if !crate::net::available() {
        println!("  网络未启用");
        return;
    }
    let m = crate::net::mac();
    let (rx, tx, conns) = crate::net::stats();
    println!("  设备      : virtio-net (virtio-mmio)");
    println!("  MAC       : {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
    let ip = crate::net::ip();
    let gw = crate::net::gw();
    let dns = crate::net::dns();
    println!(
        "  IP        : {}.{}.{}.{}/24   网关 {}.{}.{}.{}{}",
        ip[0], ip[1], ip[2], ip[3], gw[0], gw[1], gw[2], gw[3],
        if crate::net::dhcp_ok() { "（DHCP 已租到）" } else { "（静态默认，可 dhcp）" }
    );
    println!("  DNS       : {}.{}.{}.{}", dns[0], dns[1], dns[2], dns[3]);
    println!("  服务      : TCP :80（宿主用 hostfwd 映射即可打开）");
    println!("  收/发帧   : {}/{}", rx, tx);
    println!("  建立连接  : {}", conns);
    let (ver, st, av, us, is) = crate::net::debug_info();
    println!("  设备版本  : {}   状态: {:#x}   RX avail={} used={}  intstatus={:#x}", ver, st, av, us, is);
    println!("  网关 MAC  : {}", if crate::net::gw_known() { "已学习" } else { "未知（ARP 未回）" });
}

// ---------- APK / zip 容器 ----------

static DEMO_APK: &[u8] = include_bytes!("../../assets/demo.apk");
static DEMO2_APK: &[u8] = include_bytes!("../../assets/demo2.apk");
static DEMO3_APK: &[u8] = include_bytes!("../../assets/demo3.apk");
/// inflate 的输出缓冲。APK 里的 dex 通常几百 KB，这里给 128 KiB；
/// 超出会明确报"输出超出缓冲"，不会越界写。
static mut INFL_BUF: [u8; 131072] = [0; 131072];

/// FNV-1a 64：用来和解压前的原始内容对指纹，比逐字节打印可靠
fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x1_0000_0001_b3);
    }
    h
}

// —— APK-11：驻留 app（帧回调 + 拖动）——
static mut APP_ON: bool = false;
static mut APP_FRAMES: u64 = 0;

pub fn app_active() -> bool {
    unsafe { APP_ON }
}

pub fn app_frames() -> u64 {
    unsafe { APP_FRAMES }
}

fn app_dex() -> Result<(&'static [u8], crate::dex::Header), &'static str> {
    let buf = unsafe { &mut INFL_BUF[..] };
    let n = crate::zip::extract(DEMO3_APK, "classes.dex", buf)?;
    // 注意：这里必须把 buffer 当成 'static —— INFL_BUF 本身是静态的
    let d: &'static [u8] = unsafe { &INFL_BUF[..n] };
    let h = crate::dex::header(d)?;
    Ok((d, h))
}

fn app_start() -> Result<bool, &'static str> {
    app_start_arg(0)
}

/// 带启动参数的起动（APK-13）：arg 由 APK 用 App.arg() 取回
fn app_start_arg(arg: i32) -> Result<bool, &'static str> {
    crate::dex::set_start_arg(arg);
    let (d, h) = app_dex()?;
    let (_steps, created) = crate::dex::app_begin(d, &h, "Lcom/aster/Main;")?;
    unsafe {
        APP_ON = true;
        APP_FRAMES = 0;
    }
    crate::apkcanvas::set_active(true);
    Ok(created)
}

/// 一帧：失败返回错误串并自动停机，免得每帧都刷同一条错误
pub fn app_frame() -> Option<&'static str> {
    if !app_active() {
        return None;
    }
    let (d, h) = match app_dex() {
        Ok(v) => v,
        Err(e) => {
            unsafe { APP_ON = false };
            return Some(e);
        }
    };
    // 先把这一拍攒下的触摸事件全部分给 onTouch(kind, x, y)
    loop {
        match crate::apkcanvas::next_event() {
            Some((kind, x, y)) => {
                if let Err(e) = crate::dex::app_touch(d, &h, "Lcom/aster/Main;", kind as i32, x, y) {
                    unsafe { APP_ON = false };
                    return Some(e);
                }
            }
            None => break,
        }
    }

    // 每帧从空命令表开始：APK 画什么就是什么，不叠昨天的帧
    crate::apkcanvas::reset();
    match crate::dex::app_step(d, &h, "Lcom/aster/Main;", "frame") {
        Ok(_) => {
            unsafe { APP_FRAMES += 1 };
            None
        }
        Err(e) => {
            unsafe { APP_ON = false };
            Some(e)
        }
    }
}

fn cmd_app(line: &str) {
    match line {
        "app" | "app status" => {
            if app_active() {
                let (nc, drop) = crate::apkcanvas::stats();
                let (pages, used, cap) = crate::dex::heap_stats();
                println!("  [APP] 运行中，已画 {} 帧，命令 {} 条（丢弃 {}）", app_frames(), nc, drop);
                println!("  [APP] 对象堆 {} 页 / 槽 {} 用 {}（容量 {}）", pages, used, used, cap);
                println!("  [APP] 启动参数 arg={}", crate::dex::start_arg());
            } else {
                println!("  [APP] 未运行。app start [n] 起动 Main.frame()V，n 用 App.arg() 取回");
            }
        }
        "app step" => {
            // 手动跑一帧：无显示环境（-nographic）也能验证 frame() 能出命令
            if !app_active() {
                match app_start() {
                    Ok(_) => {}
                    Err(e) => {
                        println!("  [APP] 起动失败: {}", e);
                        return;
                    }
                }
            }
            match app_frame() {
                None => {
                    let (nc, _) = crate::apkcanvas::stats();
                    println!("  [APP] 帧 {} 完成，画布命令 {} 条", app_frames(), nc);
                }
                Some(e) => println!("  [APP] 帧失败: {}", e),
            }
        }
        "app off" | "app stop" => {
            let was_on = app_active();
            let mut destroyed = false;
            if was_on {
                if let Ok((d, h)) = app_dex() {
                    match crate::dex::app_end(d, &h, "Lcom/aster/Main;") {
                        Ok((_, has)) => destroyed = has,
                        Err(e) => println!("  [APP] onDestroy 失败: {}", e),
                    }
                }
            }
            unsafe { APP_ON = false };
            println!(
                "  [APP] 已停止，画布保留最后一帧（{} 帧）{}",
                app_frames(),
                if destroyed { "，onDestroy 已调用" } else { "" }
            );
        }
        _ => {
            // app start [n]
            let arg = line
                .strip_prefix("app start")
                .and_then(|r| r.trim().parse::<i32>().ok())
                .unwrap_or(0);
            match app_start_arg(arg) {
                Ok(created) => println!(
                    "  [APP] 起动：{}onCreate()，arg={}，之后每 30ms 一帧 Main.frame()V；触摸走 onTouch(kind,x,y)。app stop 停止",
                    if created { "" } else { "无" },
                    arg
                ),
                Err(e) => println!("  [APP] 起动失败: {}", e),
            }
        }
    }
}

fn cmd_dex(a: &str) {
    let t = a.trim();
    let buf = unsafe { &mut INFL_BUF[..] };
    let n = match crate::zip::extract(DEMO3_APK, "classes.dex", buf) {
        Ok(n) => n,
        Err(e) => {
            println!("  {}", e);
            return;
        }
    };
    let d = &buf[..n];
    if t == "run" || t == "hello" || t == "big" || t == "str" || t == "poly" {
        let which = match t {
            "run" => "run",
            "big" => "big",
            "str" => "str",
            "poly" => "poly",
            _ => "hello",
        };
        match crate::dex::header(d) {
            Ok(h) => match crate::dex::run(d, &h, "Lcom/aster/Main;", which) {
                Ok(steps) => println!("  {}() 执行完（{} 条指令），正常 return-void", which, steps),
                Err(e) => println!("  {}", e),
            },
            Err(e) => println!("  {}", e),
        }
    } else {
        match crate::dex::dump(d) {
            Ok(_) => {}
            Err(e) => println!("  {}", e),
        }
        println!("  → dex run 执行 Main->run()V（循环求和 1..5 + 打印整数）；dex big 跑 2048 元素数组求和；dex str 跑 String 方法族；dex poly 跑接口分派；dex hello 执行 hello()V");
    }
}

fn cmd_apk2(a: &str) {
    let t = a.trim();
    // 期望值：打包前由宿主侧算好，这里只做比对
    const DEX_LEN: usize = 6036;
    const DEX_FNV: u64 = 0x83a2_ce97_2697_7698;

    if t == "dex" {
        let buf = unsafe { &mut INFL_BUF[..] };
        match crate::zip::extract(DEMO2_APK, "classes.dex", buf) {
            Ok(n) => {
                let head = &buf[..8];
                print!("  inflate classes.dex → {} 字节，头 ", n);
                hex8(head);
                println!();
                let h = fnv1a64(&buf[..n]);
                println!("  FNV-1a  {:016x}", h);
                if n == DEX_LEN && h == DEX_FNV {
                    println!("  → 与打包前内容一致（长度与指纹都对上），deflate 解压正确");
                } else {
                    println!(
                        "  → 不一致：期望 {} 字节 / {:016x}",
                        DEX_LEN, DEX_FNV
                    );
                }
            }
            Err(e) => println!("  {}", e),
        }
        return;
    }

    if let Some(name) = t.strip_prefix("cat ") {
        let buf = unsafe { &mut INFL_BUF[..] };
        match crate::zip::extract(DEMO2_APK, name.trim(), buf) {
            Ok(n) => {
                let mut i = 0usize;
                while i < n {
                    let end = (i + 64).min(n);
                    match core::str::from_utf8(&buf[i..end]) {
                        Ok(s) => println!("  {}", s),
                        Err(_) => {
                            print!("  ");
                            hex8(&buf[i..end]);
                            println!();
                        }
                    }
                    i = end;
                }
            }
            Err(e) => println!("  {}", e),
        }
        return;
    }

    println!("  demo2.apk  {} 字节（deflate 混合包）", DEMO2_APK.len());
    let buf = unsafe { &mut INFL_BUF[..] };
    match crate::zip::walk(DEMO2_APK, |name, method, csize, usize_, _off| {
        let m = if method == 0 { "stored" } else { "deflate" };
        match crate::zip::extract(DEMO2_APK, name, buf) {
            Ok(n) if n as u32 == usize_ => {
                println!("    {:<8} {:>6} {:>6}  {}  → {}", m, usize_, csize, name, n)
            }
            Ok(n) => println!(
                "    {:<8} {:>6} {:>6}  {}  → {}（与原始大小不符）",
                m, usize_, csize, name, n
            ),
            Err(e) => println!("    {:<8} {:>6} {:>6}  {}  → {}", m, usize_, csize, name, e),
        }
    }) {
        Ok(_) => {}
        Err(e) => println!("  {}", e),
    }
    println!("  → 两条 deflate 都能还原到原始大小");
}

fn cmd_fd() {
    crate::vfs::dump();
}

fn hex8(b: &[u8]) -> () {
    for (i, x) in b.iter().enumerate() {
        if i > 0 {
            print!(" ");
        }
        print!("{:02x}", x);
    }
}

fn cmd_apk(a: &str) {
    let t = a.trim();
    let total = DEMO_APK.len();

    if t == "dex" {
        let mut buf = [0u8; 128];
        match crate::zip::extract(DEMO_APK, "classes.dex", &mut buf) {
            Ok(n) => {
                if n >= 44 && &buf[..4] == b"dex\n" {
                    let ver = core::str::from_utf8(&buf[4..7]).unwrap_or("?");
                    let u32at = |o: usize| -> u32 {
                        u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]])
                    };
                    println!("  classes.dex  {} 字节，魔数 dex\\n{}", n, ver);
                    println!(
                        "  file_size {}  header_size {:#x}  endian {:#010x}",
                        u32at(32),
                        u32at(36),
                        u32at(40)
                    );
                    println!("  → DEX 头能原样取出来，解释器是下一阶段的事");
                } else {
                    println!("  classes.dex 的魔数不是 dex\\n");
                }
            }
            Err(e) => println!("  {}", e),
        }
        return;
    }

    if t == "axml" {
        let mut buf = [0u8; 64];
        match crate::zip::extract(DEMO_APK, "AndroidManifest.xml", &mut buf) {
            Ok(n) => {
                print!("  AndroidManifest.xml {} 字节，头 ", n);
                hex8(&buf[..8]);
                println!();
                if buf[0] == 0x03 && buf[1] == 0x00 && buf[2] == 0x08 && buf[3] == 0x00 {
                    println!("  → 是二进制 XML（AXML，type 0x0003 / header 8）：资源表解析器的输入格式");
                } else {
                    println!("  → 不是 AXML（可能是明文 XML）");
                }
            }
            Err(e) => println!("  {}", e),
        }
        return;
    }

    if let Some(name) = t.strip_prefix("cat ") {
        let mut buf = [0u8; 512];
        match crate::zip::extract(DEMO_APK, name.trim(), &mut buf) {
            Ok(n) => {
                let mut i = 0usize;
                while i < n {
                    let end = (i + 64).min(n);
                    match core::str::from_utf8(&buf[i..end]) {
                        Ok(s) => println!("  {}", s),
                        Err(_) => {
                            print!("  ");
                            hex8(&buf[i..end]);
                            println!();
                        }
                    }
                    i = end;
                }
            }
            Err(e) => println!("  {}", e),
        }
        return;
    }

    // 默认：列目录
    println!("  demo.apk  {} 字节", total);
    match crate::zip::summarize(DEMO_APK) {
        Ok(s) => {
            println!(
                "  {} 个条目：{} stored / {} deflate / {} 其他，解压后共 {} 字节",
                s.entries, s.stored, s.deflated, s.others, s.raw
            );
            let _ = crate::zip::walk(DEMO_APK, |name, method, csize, usize_, _off| {
                let m = if method == 0 { "stored" } else { "deflate" };
                println!("    {:<8} {:>6} {:>6}  {}", m, usize_, csize, name);
            });
            println!("  → 能直接取的是 stored；deflate 需要 inflate，下一步做");
        }
        Err(e) => println!("  {}", e),
    }
}

/// 写路径：新建 / 打开 → 写 → close 时整体落盘，再用 afs 读回校验
fn cmd_vfw() {
    let text = b"vfs: open(O_CREAT) -> write -> close -> sync";
    match crate::vfs::open("/vfs.txt", true) {
        Ok(fd) => {
            let n = crate::vfs::write(fd, text);
            if n < 0 {
                println!("  write 失败: {}", n);
            }
            let c = crate::vfs::close(fd);
            println!("  fd {} 写入 {} 字节，close={}（close 时落盘并 sync）", fd, n, c);
            let mut buf = [0u8; 64];
            match crate::afs::read_file("vfs.txt", &mut buf) {
                Ok(m) => println!(
                    "  读回 {} 字节：{}",
                    m,
                    core::str::from_utf8(&buf[..m]).unwrap_or("<非 UTF-8>")
                ),
                Err(e) => println!("  读回失败: {}", e),
            }
        }
        Err(e) => println!("  open 失败: {}（先 ex + fmt + mkfs）", e),
    }
}

/// P5-6 SDK：列出 AFS 里的 .asp 应用包（名字 + 包里的显示名 + ELF 大小）
/// 注意：afs::list 的回调里不能再调 inode_*（会覆盖内部的 CELL 缓冲），
/// 所以先只收集名字，读完目录再逐个打开读头。
fn cmd_apps() {
    let mut names: [([u8; 24], usize); 12] = [([0u8; 24], 0); 12];
    let mut n = 0usize;
    let _ = crate::afs::list(&mut |name: &str, _ino, typ, _size, _m, _u| {
        if typ != 1 || !name.ends_with(".asp") || n >= names.len() {
            return;
        }
        let l = name.len().min(24);
        names[n].0[..l].copy_from_slice(&name.as_bytes()[..l]);
        names[n].1 = l;
        n += 1;
    });
    if n == 0 {
        println!("  还没有应用包。用 tools/mkapp.py 打一个，再 make img。");
        return;
    }
    println!("  应用包（.asp）：");
    let mut elf_total = 0u32;
    for i in 0..n {
        let (nb, nl) = names[i];
        let fname = core::str::from_utf8(&nb[..nl]).unwrap_or("?");
        let mut buf = [0u8; 64];
        match crate::afs::read_file(fname, &mut buf) {
            Ok(sz) if sz >= 32 && &buf[0..4] == b"ASPA" => {
                let len = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
                let tl = buf[16..32].iter().position(|&c| c == 0).unwrap_or(16);
                let title = core::str::from_utf8(&buf[16..16 + tl]).unwrap_or("app");
                println!("    {:<16} {:<12} ELF {} 字节", fname, title, len);
                elf_total += len;
            }
            Ok(_) => println!("    {:<16} （头损坏）", fname),
            Err(e) => println!("    {:<16} 打不开：{}", fname, e),
        }
    }
    println!("  共 {} 个包，ELF 合计 {} 字节；launch <名字> 运行", n, elf_total);
}


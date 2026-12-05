// Aster Kernel — 桌面刷新调度
//
// 只在两件事上重画：终端内容变了（并且距上次刷新超过 70ms），或者鼠标动了窗口。
// 光标是独立图层，移动不触发整屏重绘，只搬自己那块像素。
#![allow(static_mut_refs)]

use crate::{fb, input, timer};

const MIN_INTERVAL_MS: u64 = 70;

static mut LAST: u64 = 0;
static mut BLINK: bool = true;
static mut DRAG: usize = usize::MAX;
static mut LASTM: (i32, i32) = (-1, -1);
static mut APP_MS: u64 = 0;
static mut OFF_X: i32 = 0;
// 浏览器内容区拖动滚动：按下点位置 + 当时的滚动偏移
static mut WSC: usize = usize::MAX;
static mut WSC_Y0: i32 = 0;
static mut WSC_S0: i32 = 0;
// 按下在链接上时先挂起，松手且没拖动才真的跳转
static mut LINK: Option<&'static str> = None;
static mut LINK_XY: (i32, i32) = (0, 0);
static mut OFF_Y: i32 = 0;

pub fn tick() {
    if !fb::available() {
        return;
    }
    // bootframe 冻结期间不要重绘，否则一帧动画立刻被桌面盖掉
    if crate::bootanim::holding() {
        crate::cursor::update();
        return;
    }

    // 光标闪烁是唯一"没有输入也要重画"的理由：500 ms 一个相位，相位一变就整屏重绘
    let now0 = timer::now_ms();
    let blink = (now0 / 500) % 2 == 0;
    if blink != unsafe { BLINK } {
        unsafe {
            BLINK = blink;
            LAST = now0;
        }
        crate::cursor::invalidate();
        redraw();
    }

    let mut want = handle_mouse();
    // 窗口弹出的微缩放：动效期间每帧都要重画（几何在变，绘制管线自会重贴那层）
    let animating = fb::animate();
    if animating {
        want = true;
    }

    // 滚轮：指针落在设置窗里才滚设置页（包页 3 行、格式页翻页）
    let wheel = input::take_wheel();
    if wheel != 0 && fb::win_state(1) == 1 {
        let w = fb::win(1);
        let (mx, my) = input::mouse_pos();
        let inside = mx >= w.x && mx < w.x + w.w as i32
            && my >= w.y && my < w.y + w.h as i32;
        if inside && crate::settings::wheel(wheel) {
            want = true;
        }
    }

    // 控件页的悬停高亮 + 键盘输入（输入框聚焦时字符先被它吃掉，不进终端）
    if crate::settings::page() == 7 && fb::win_state(1) == 1 {
        let w = fb::win(1);
        let (mx, my) = input::mouse_pos();
        if crate::uilab::set_hover(crate::uilab::hover_at(w, mx, my)) {
            want = true;
        }
        if handle_lab_keys() {
            want = true;
        }
    }

    // 网络窗的 Wi-Fi 密码框聚焦时，字符先交给 Wi-Fi 状态机
    if fb::focus() == 2 && crate::wifi::editing() && handle_wifi_keys() {
        want = true;
    }

    // APK 帧回调：30ms 一拍，交给 dex 跑 Main.frame()V，跑完就重绘
    if crate::shell::app_active() {
        let now = timer::now_ms();
        if now.saturating_sub(unsafe { APP_MS }) >= 30 {
            unsafe { APP_MS = now };
            if crate::shell::app_frame().is_some() {
                want = true;
            }
        }
    }
    let now = timer::now_ms();
    let dirty = crate::term::dirty();

    if want {
        // 鼠标一动、点了键、开了窗：壁纸层可能被盖过，重擦一次才不留残影
        fb::ask_wall();
    }
    // 普通终端/鼠标更新保持 70ms 节流；窗口缩放动效期间放到 16ms，避免 220ms 动画被切成几帧。
    let interval = if animating { 16 } else { MIN_INTERVAL_MS };
    if (want || dirty) && now.saturating_sub(unsafe { LAST }) >= interval {
        unsafe { LAST = now };
        crate::cursor::invalidate();
        redraw();
    }
    crate::cursor::update();
}

/// 控件页的键盘：只在设置窗口聚焦、无前台任务时把字符交给 uilab
fn handle_lab_keys() -> bool {
    let mut want = false;
    // 浏览器聚焦时，地址栏编辑态接管键盘；不在编辑就原样留给终端
    if fb::focus() == 3 {
        if crate::web::editing() {
            while let Some(c) = input::read_char() {
                crate::web::key(c);
                want = true;
            }
        }
        return want;
    }
    // 用户 app 有焦点时先把字符交给它（事件队列），其余照旧
    if crate::appwin::focused() {
        while let Some(c) = input::read_char() {
            if !crate::appwin::key(c) {
                break;
            }
            want = true;
        }
        return want;
    }
    if fb::focus() != 1 || crate::tty::fg() != 0 {
        return false;
    }
    while let Some(c) = input::read_char() {
        if crate::uilab::key(c) {
            want = true;
        } else {
            // 输入框没聚焦时打回字符环，让终端/内核 shell 照常收
            input::push_char(c);
            break;
        }
    }
    want
}

/// 网络窗 Wi-Fi 密码输入：退格、回车和可打印字符都由 wifi 模块消费
fn handle_wifi_keys() -> bool {
    let mut want = false;
    while let Some(c) = input::read_char() {
        crate::wifi::key(c);
        want = true;
    }
    if want {
        // 密码圆点、连接状态和错误文案都在网络窗层内；只触发整屏重绘不会重贴旧层。
        fb::layer_invalidate(2);
        if !crate::wifi::editing() {
            crate::kb::set_open(false);
        }
    }
    want
}

pub fn redraw() {
    crate::cursor::forget();
    // 关键：每次整屏重画都把壁纸整块贴回。以前只贴"脏区"，光标擦除留下的
    // 旧像素（开机那一刻存下的 Splash）不在脏区里，于是一直留在后台缓冲里，
    // 被保存成"底图"后再贴出来 —— 就是那块跟着鼠标跑的 Aster 字。
    fb::ask_wall();
    crate::shell::render_dashboard();
    // 用户 app 的窗口画在最后（最上层）
    crate::appwin::compose();
    // virtio-gpu：整帧画完才推一次，主机不会看到半成品（ramfb 时这里是空操作）
    fb::present();
}

/// 处理悬停、点击、拖拽，返回"需要重绘"
fn handle_mouse() -> bool {
    if !input::mouse_available() {
        return false;
    }
    let mut want = false;
    let (mx, my) = input::mouse_pos();

    // 侧栏悬停
    if fb::set_side_hover(fb::sidebar_item_at(mx, my)) {
        want = true;
    }

    while let Some((x, y, pressed)) = input::take_click() {
        // 用户 app 窗口在最上层：先吃点击
        if crate::appwin::is_open() && crate::appwin::click(x, y) {
            want = true;
            continue;
        }
        // 软键盘最优先：手机上没有硬件键盘，点一下键就等于敲一下字
        if let Some(k) = crate::kb::hit(x, y) {
            if pressed {
                match k {
                    crate::kb::Key::Chip(idx) => {
                        // 一键命令：整串塞进字符环，末尾补回车 → 下一拍 read_line 直接执行
                        for b in crate::kb::CHIPS[idx].as_bytes() {
                            input::push_char(*b);
                        }
                        input::push_char(b'\r');
                    }
                    crate::kb::Key::Ch(k) => match k {
                        crate::kb::K_CLOSE => crate::kb::set_open(false),
                        crate::kb::K_BACKSPACE => input::push_char(0x7F),
                        crate::kb::K_ENTER => input::push_char(b'\r'),
                        _ => input::push_char(k),
                    },
                }
                want = true;
            }
            crate::cursor::invalidate();
            continue;
        }
        // dock 上的窗口格子：点已聚焦的 → 最小化回 dock；点其它 → 打开并抬升
        if let Some(i) = fb::dock_hit(x, y) {
            if pressed && i == 4 {
                // 星语工作台：桌面直接拉起，不经过终端
                crate::shell::request_xide();
                crate::kb::set_open(false);
                want = true;
                continue;
            }
            if pressed && i == 0 {
                // 桌面终端改由用户态 aterm 承担，内核那扇窗退役
                crate::shell::request_term();
                crate::kb::set_open(false);
                want = true;
                continue;
            }
            if pressed {
                if fb::win_state(i) == 1 && fb::focus() == i {
                    fb::minimize_win(i);
                } else {
                    fb::show_win(i);
                    // 浏览器按 PC 习惯一开就铺满桌面可用区
                    if i == 3 && !fb::is_max(3) {
                        fb::toggle_max(3);
                    }
                }
                crate::kb::set_open(false);
                want = true;
            }
            continue;
        }
        // 画布优先：落在 APK 画布上的点不给桌面（否则会当成点窗口）
        if crate::apkcanvas::active() {
            if let Some((cx, cy)) = crate::apkcanvas::screen_to_canvas(x, y) {
                crate::apkcanvas::push_touch(cx, cy, pressed);
                crate::cursor::invalidate();
                want = true;
                continue;
            }
        }
        if pressed {
            // 点窗口：抬到最上层并聚焦；落在标题栏上就开始拖
            if let Some(i) = fb::hit_top(x, y) {
                // 点终端窗口的内容区 → 弹出软键盘（手机端唯一的输入入口）
                let w0 = fb::win(i);
                if i == 0
                    && y > w0.y + 44
                    && y < w0.y + w0.h as i32 - 24
                    && !crate::kb::open()
                {
                    crate::kb::set_open(true);
                    want = true;
                }
                // 浏览器地址栏：后退 / 首页 / 点地址进编辑态
                if i == 3 && y >= w0.y + 44 && y <= w0.y + 82 {
                    if x >= w0.x + 8 && x <= w0.x + 52 {
                        if crate::web::back() {
                            want = true;
                            continue;
                        }
                    } else if x >= w0.x + 56 && x <= w0.x + 96 {
                        crate::web::open_home();
                        want = true;
                        continue;
                    } else if x > w0.x + 100 && x < w0.x + w0.w as i32 - 70 {
                        crate::web::begin_edit();
                        if !crate::kb::open() {
                            crate::kb::set_open(true);
                        }
                        want = true;
                        continue;
                    }
                }
                // 浏览器内容区：带 href 的行先记下目标，松手时没怎么动才跳，
                // 这样手指压着链接也能上下拖动滚动
                if i == 3 && y > w0.y + 42 {
                    // 内容起点 = 窗口顶 + 标题栏 44；link_at 内部再减 38 的地址栏
                    if let Some(href) = crate::web::link_at(
                        x as u32,
                        y as u32,
                        (w0.y + 44) as u32,
                        (w0.y + w0.h as i32) as u32,
                    ) {
                        unsafe {
                            LINK = Some(href);
                            LINK_XY = (x, y);
                        }
                    }
                    // 不论有没有压在链接上，这一按都先交给内容区拖动滚动
                    unsafe {
                        WSC = 3;
                        WSC_Y0 = y;
                        WSC_S0 = crate::web::scroll_pos();
                    }
                }
                // 标题栏三个圆点：红关、黄收起、绿最大化/还原
                if let Some(b) = fb::title_button_at(i, x, y) {
                    let w = fb::win(i);
                    fb::raise(i);
                    match b {
                        fb::Btn::Close => fb::close_win(i),
                        fb::Btn::Min => fb::minimize_win(i),
                        fb::Btn::Max => fb::toggle_max(i),
                    }
                    // 最小化/最大化之后窗口几何变了，键盘留着自己挡自己 → 一并收起
                    crate::kb::set_open(false);
                    // 旧位置（最大化时还要连新位置一起）擦回壁纸再整桌重画
                    fb::restore_wall(
                        (w.x - 30).max(0) as u32,
                        (w.y - 12).max(0) as u32,
                        (w.w + 60).min(1024) as u32,
                        (w.h + 64).min(768) as u32,
                    );
                    let nw = fb::win(i);
                    fb::restore_wall(
                        (nw.x - 30).max(0) as u32,
                        (nw.y - 12).max(0) as u32,
                        (nw.w + 60).min(1024) as u32,
                        (nw.h + 64).min(768) as u32,
                    );
                    fb::draw_sidebar();
                    fb::draw_all();
                    crate::cursor::invalidate();
                    want = true;
                    continue;
                }
                // "控件"页（设置第 8 页）先吃点击：按钮 / 输入框 / 列表 / 滚动条 / 对话框
                if i == 1 && crate::settings::page() == 7 {
                    let hv = crate::uilab::hover_at(w0, x, y);
                    crate::uilab::set_hover(hv);
                    if let Some(a) = crate::uilab::hit(w0, x, y) {
                        crate::uilab::act(a);
                        want = true;
                        continue;
                    }
                    if crate::uilab::dialog_open() {
                        // 对话框开着时点空白也吞掉，避免误拖窗口
                        want = true;
                        continue;
                    }
                }
                // 设置面板：导航、壁纸色卡、用户行、电源按钮
                if i == 1 {
                    if let Some(a) = crate::settings::hit(w0, x, y) {
                        match a {
                            crate::settings::Act::Page(p) => {
                                crate::settings::set_page(p);
                                fb::set_side_active(if p == 8 { 5 } else { 1 });
                                fb::layer_invalidate(1);
                            }
                            crate::settings::Act::Wall(k) => {
                                crate::settings::set_wall(k);
                                fb::recache_wall();
                                fb::ask_wall();
                                fb::layer_invalidate_all();
                            }
                            crate::settings::Act::Check => crate::settings::run_check(),
                            crate::settings::Act::Su(n) => {
                                let name = crate::auth::user(n).0;
                                if let Err(e) = crate::auth::su(name) {
                                    crate::println!("[SET] 切换用户失败：{}", e);
                                }
                            }
                            crate::settings::Act::Poweroff => crate::power::poweroff(),
                            crate::settings::Act::Reboot => crate::power::reboot(),
                            crate::settings::Act::DevTap => {
                                crate::println!("[SET] 版本号连点 {} 次", crate::settings::dev_taps());
                            }
                        }
                        fb::layer_invalidate(1);
                        crate::ui::redraw();
                        crate::cursor::invalidate();
                        want = true;
                        continue;
                    }
                }
                // 网络窗：Wi-Fi 扫描、选热点、密码框和连接按钮
                if i == 2 {
                    if let Some(a) = crate::wifi::hit(w0, x, y) {
                        match a {
                            crate::wifi::Act::Scan => {
                                crate::wifi::start_scan();
                                crate::kb::set_open(false);
                            }
                            crate::wifi::Act::Select(n) => {
                                crate::wifi::select(n);
                                if crate::wifi::editing() {
                                    crate::kb::set_open(true);
                                } else {
                                    crate::kb::set_open(false);
                                }
                            }
                            crate::wifi::Act::EditPwd => {
                                crate::wifi::begin_password();
                                crate::kb::set_open(true);
                            }
                            crate::wifi::Act::TogglePwd => crate::wifi::toggle_show(),
                            crate::wifi::Act::Connect => {
                                crate::wifi::connect();
                                crate::kb::set_open(false);
                            }
                            crate::wifi::Act::Cancel => {
                                crate::wifi::cancel();
                                crate::kb::set_open(false);
                            }
                            crate::wifi::Act::Disconnect => crate::wifi::disconnect(),
                        }
                        fb::layer_invalidate(2);
                        crate::ui::redraw();
                        crate::cursor::invalidate();
                        want = true;
                        continue;
                    }
                }
                fb::raise(i);
                want = true;
                if fb::title_hit(i, y) {
                    let w = fb::win(i);
                    unsafe {
                        DRAG = i;
                        OFF_X = x - w.x;
                        OFF_Y = y - w.y;
                    }
                }
                continue;
            }
            // 点侧栏：切换选中并打开对应窗口
            if let Some(s) = fb::sidebar_item_at(x, y) {
                fb::set_side_active(s);
                if s == 4 {
                    // 星语：点侧栏直接拉起工作台，不用在终端敲 launch；
                    // 已经在前台就不再排队，避免关掉后被连开一次
                    if crate::appwin::is_open() {
                        want = true;
                        continue;
                    }
                    crate::shell::request_xide();
                    crate::kb::set_open(false);
                    want = true;
                    continue;
                }
                if s == 5 {
                    // 任务管理器：设置窗的监视页，桌面直接打开，不依赖开发者模式
                    crate::settings::open_task_manager();
                    fb::set_side_active(5);
                    fb::show_win(1);
                    fb::layer_invalidate(1);
                    crate::kb::set_open(false);
                    want = true;
                    continue;
                }
                let which = match s {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    _ => 3,
                };
                // 点自己已经聚焦的图标 = 收起来；否则打开
                if fb::win_state(which) == 1 && fb::focus() == which {
                    fb::minimize_win(which);
                } else {
                    fb::show_win(which);
                }
                crate::kb::set_open(false);
                want = true;
                continue;
            }
        } else {
            // 松手：如果按下时压在链接上、而且几乎没移动，才算一次点击
            unsafe {
                if let Some(href) = LINK {
                    let (lx, ly) = LINK_XY;
                    if (x - lx).abs() + (y - ly).abs() < 12 {
                        crate::web::open_addr(href);
                        want = true;
                    }
                    LINK = None;
                }
                WSC = usize::MAX;
            }
            // 松手：拖拽期间省了阴影，这里补一次完整的
            if unsafe { DRAG } != usize::MAX {
                let i = unsafe { DRAG };
                unsafe { DRAG = usize::MAX };
                let w = fb::win(i);
                fb::restore_wall(
                    (w.x - 30).max(0) as u32,
                    (w.y - 12).max(0) as u32,
                    (w.w + 60).min(1024) as u32,
                    (w.h + 64).min(768) as u32,
                );
                fb::draw_sidebar();
                fb::draw_all();
                crate::cursor::invalidate();
                want = true;
            }
        }
    }

    // 画布拖动：按住左键在画布上移动 → move 队列
    if crate::apkcanvas::active() {
        let down = input::mouse_buttons() & 1 != 0;
        if down && (mx, my) != unsafe { LASTM } {
            if let Some((cx, cy)) = crate::apkcanvas::screen_to_canvas(mx, my) {
                crate::apkcanvas::push_move(cx, cy);
                want = true;
            }
            unsafe { LASTM = (mx, my) };
        }
        if !down {
            unsafe { LASTM = (-1, -1) };
        }
    }

    // 浏览器内容区拖动：手指上移 → 内容跟手上滚（1:1.6 提速）
    if unsafe { WSC } != usize::MAX {
        let d = unsafe { WSC_Y0 } - my;
        if d != 0 {
            crate::web::scroll_to(unsafe { WSC_S0 } + d * 16 / 10);
            want = true;
        }
    }
    if unsafe { DRAG } != usize::MAX {
        let i = unsafe { DRAG };
        let w = fb::win(i);
        let nx = (mx - unsafe { OFF_X }).clamp(80 - w.w as i32, 1024 - 80);
        let ny = (my - unsafe { OFF_Y }).clamp(40, 768 - 80);
        if nx != w.x || ny != w.y {
            fb::move_window_ex(i, nx, ny, false); // 拖动中不画阴影，手感跟手
            want = true;
        }
    }
    want
}

pub fn dragging() -> bool {
    (unsafe { DRAG }) != usize::MAX
}

# 开发者模式

Aster OS 在「设置 → 关于」里保留了隐藏手势：连续点击 **系统版本** 行 7 次，即可激活开发者模式。

## 行为

- 桌面侧栏的「任务」入口对所有用户开放，点击后直接打开任务管理器（设置窗第 8 页），可查看物理内存、内存页、任务数、CPU 采样、进程表和 AFS 占用；串口 shell 也可用 `taskmgr`、`monitor` 或 `mnt` 打开。
- 未激活开发者模式时，设置窗口左侧导航中的「监视」项隐藏，普通设置导航调用 `set_page(8)` 会被拒绝；桌面「任务」入口走 `settings::open_task_manager()`，不依赖开发者模式。
- 第 7 次点击后激活，自动进入「监视」页；关于页显示绿色提示：`开发者模式 · 已激活 · 监视/调试页可用`。
- 已激活后再点击版本号，会直接打开「监视」页。
- 激活状态写入 AsterFS 根目录的 `devmode.cfg`（内容 `dev=1`）；下次启动时 `settings::load_dev_mode()` 自动恢复。没有磁盘或文件不可读时保持关闭。

## 实现位置

- `kernel/src/settings.rs`：`DEV_MODE`、`DEV_TAPS`、`dev_tap()`、`load_dev_mode()`、`save_dev_mode()`、`open_task_manager()`、`draw_monitor()`、导航命中与关于页绘制。
- `kernel/src/ui.rs`：处理 `Act::DevTap`、`Act::Page(8)` 与桌面侧栏「任务」点击。
- `kernel/src/fb.rs`：桌面侧栏第 6 项、任务管理器动态标题与高亮。
- `kernel/src/sched.rs`、`kernel/src/mmu.rs`：提供任务列表、任务名、CPU 时间、每任务内存和常驻页统计。
- `kernel/src/main.rs`：AsterFS 与用户库初始化后调用 `settings::load_dev_mode()`。

## 关闭方式

当前版本提供激活入口，不提供桌面内“关闭开发者模式”按钮。需要关闭时，删除 AsterFS 根目录的 `devmode.cfg` 后重启；或在串口 shell 中使用文件管理命令删除该文件。

# 开发者模式

Aster OS 1.0.2 在「设置 → 关于」里保留了隐藏手势：连续点击 **系统版本** 行 7 次，即可激活开发者模式。

## 行为

- 未激活时，左侧导航中的「监视」页隐藏，`set_page(8)` 也会拒绝直接跳转。
- 第 7 次点击后激活，自动进入「监视」页；关于页显示绿色提示：`开发者模式 · 已激活 · 监视/调试页可用`。
- 已激活后再点击版本号，会直接打开「监视」页。
- 激活状态写入 AsterFS 根目录的 `devmode.cfg`（内容 `dev=1`）；下次启动时 `settings::load_dev_mode()` 自动恢复。没有磁盘或文件不可读时保持关闭。

## 实现位置

- `kernel/src/settings.rs`：`DEV_MODE`、`DEV_TAPS`、`dev_tap()`、`load_dev_mode()`、`save_dev_mode()`、导航命中与关于页绘制。
- `kernel/src/ui.rs`：处理 `Act::DevTap` 与 `Act::Page(8)`。
- `kernel/src/main.rs`：AsterFS 与用户库初始化后调用 `settings::load_dev_mode()`。

## 关闭方式

当前版本提供激活入口，不提供桌面内“关闭开发者模式”按钮。需要关闭时，删除 AsterFS 根目录的 `devmode.cfg` 后重启；或在串口 shell 中使用文件管理命令删除该文件。

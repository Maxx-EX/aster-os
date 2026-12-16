//! 版本号唯一来源。
//!
//! 仓库根目录 `VERSION` 文件是唯一可改的地方，`kernel/build.rs` 把它读成
//! `ASTER_VERSION` 环境变量；这里的常量只是给内核各处引用，避免 1.0.x
//! 的字面量散落在 fb / settings / update / shell 里，升版本时改漏一处。
pub const VERSION: &str = env!("ASTER_VERSION");

/// `Aster 1.0.7`
pub const FULL: &str = concat!("Aster ", env!("ASTER_VERSION"));

/// `v1.0.7`
pub const TAG: &str = concat!("v", env!("ASTER_VERSION"));

/// `Aster 1.0.7  ARM64`
pub const FULL_ARCH: &str = concat!("Aster ", env!("ASTER_VERSION"), "  ARM64");

/// `v1.0.7  ARM64`
pub const TAG_ARCH: &str = concat!("v", env!("ASTER_VERSION"), "  ARM64");

/// 设置页“检查更新”后的提示
pub const LATEST_NOTE: &str =
    concat!("已是最新 v", env!("ASTER_VERSION"), " · 离线镜像不含远端回滚");

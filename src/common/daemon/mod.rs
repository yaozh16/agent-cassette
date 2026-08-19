//! 后台守护进程管理（`-d` 后台启动 / `stop` / `status`），主进程与 web 二进制共用。

pub mod runner;

pub use runner::*;

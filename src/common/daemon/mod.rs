//! 后台守护进程管理（`-d` 后台启动 / `stop` / `status`），主进程与 web 二进制共用。

mod lock;
mod readiness;
pub mod runner;

pub use lock::{acquire_instance_lock, InstanceLock};
pub use readiness::{clear_readiness, publish_readiness};
pub use runner::*;

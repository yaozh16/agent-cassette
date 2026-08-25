//! 运行 / 剧本 / 账号 / 状态四个管理面。

pub mod account;
pub mod config;
pub mod group;
pub mod runtime;
pub mod script;
pub mod state;

pub use account::{create_account_control, AccountControl};
pub use config::*;
pub use group::{GroupControl, ServiceGroupConfig};
pub use runtime::policy::*;
pub use runtime::{create_runtime_control, RuntimeControl};
pub use script::{create_script_control, create_script_control_with_updates, ScriptControl};
pub use state::{create_state_handle, ControlState, ControlStateHandle, StateStore};

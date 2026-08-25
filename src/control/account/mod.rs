//! 账号管理面。

pub mod api;
pub mod config;
pub mod dispatch;
pub mod health;
pub mod quota;
pub mod vault;

pub use api::{create_account_control, AccountControl};

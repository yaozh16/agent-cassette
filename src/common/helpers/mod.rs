//! 通用工具集（时间 / 错误 / 序列化 / 校验）。

pub mod error;
pub mod serde;
pub mod time;
pub mod validate;

pub use validate::validate_id;

pub(crate) mod connect;
pub(crate) mod merge;

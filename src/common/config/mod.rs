//! 配置自管理：Config trait 与 section 注册表。

mod diagnostic;
pub mod section;
pub mod trait_impl;

pub use section::*;
pub use trait_impl::*;

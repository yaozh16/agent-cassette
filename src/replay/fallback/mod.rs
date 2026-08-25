//! 剧本缺失回退转发（miss → 真实转发链路）。

pub mod config;
pub mod decision;

pub use config::*;
pub use decision::decide;

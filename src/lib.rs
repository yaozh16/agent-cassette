//! Agent Cassette —— 统一 LLM 端点（转发 / 录制 / 回放）。
//!
//! crate 入口：仅作声明与导出（mod + pub use），业务实现位于各 container 子模块。

pub mod bootstrap;
pub mod common;
pub mod config;
mod config_loader;
pub mod control;
pub mod gateway;
pub mod mcp;
pub mod profile;
pub mod proxy;
pub mod recorder;
pub mod replay;
pub mod script_store;
pub mod telemetry;
pub mod tool;
pub mod upstream;
pub mod vcr;

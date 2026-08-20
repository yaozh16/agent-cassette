//! 运行时控制面状态持久化（ControlState）：单文件 JSON 全量快照。
//!
//! 覆盖默认组策略、服务组配置与治理配置的运行期变更（见 docs/architecture/
//! 07-runtime-state-persistence.zh.md）；快照语义：state 文件存在时以 state 为准。

pub mod config;
pub mod data;
pub mod store;

pub use config::*;
pub use data::*;
pub use store::*;

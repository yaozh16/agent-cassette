//! MCP 网关平面：stdio JSON-RPC 的录制（直通观测）与回放（内容寻址）。
//!
//! 组成：
//! - `store`：磁带存取（{root}/{session}/v{N}.meta.json + calls.jsonl）
//! - `service`：帧配对与回放匹配核心
//! - `shim`：`agent-cassette mcp` 子命令运行时（agent 经 mcpServers 配置接入）

pub mod config;
pub mod service;
pub mod shim;
pub mod store;

pub use config::McpConfig;
pub use service::{canonical_json, McpService};
pub use shim::{run_record_shim, run_replay_shim};
pub use store::McpStore;

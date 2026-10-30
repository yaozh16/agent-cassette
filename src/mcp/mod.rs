//! MCP 网关平面：stdio 与 Streamable HTTP 双传输的录制（直通观测）与
//! 回放（内容寻址）。
//!
//! 组成：
//! - `store`：磁带存取（{root}/{session}/v{N}.meta.json + calls.jsonl）
//! - `service`：帧配对、HTTP 观测与回放匹配核心（传输无关）
//! - `shim`：stdio 传输的 `agent-cassette mcp` 子命令运行时
//! - `http`：Streamable HTTP 传输的数据面（agent remote url 直接接入）

pub mod config;
pub mod http;
pub mod service;
pub mod shim;
pub mod store;

pub use config::McpConfig;
pub use service::{canonical_json, McpService, McpUpstream};
pub use shim::{run_record_shim, run_replay_shim};
pub use store::McpStore;

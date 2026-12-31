//! MCP Streamable HTTP 平面：agent 直接以 remote url 接入网关
//! （`/mcp/{mode}/sessions/{session}/mcp`），录制透明转发真实 server
//! 并观测，回放从磁带按内容寻址应答。
//!
//! 生命周期（Streamable HTTP，2025-03-26）：
//! - POST：JSON-RPC 请求（有 id → json 或 sse 响应；通知 → 202）
//! - GET：server 主动 SSE 通道（录制透传；回放 405）
//! - DELETE：会话终止（录制转发；回放 204）
//! - Mcp-Session-Id：录制透传上游签发值；回放合成

pub mod handlers;

pub use handlers::routes;

//! MCP 磁带调用记录：一次完整 JSON-RPC 请求→响应交换。

use serde::{Deserialize, Serialize};

/// calls.jsonl 的一行：一次 id 配对完成的调用（tools/call、initialize、
/// tools/list 等）。request_raw/response_raw 逐字保留，匹配与回放都以
/// 原文为准；canonical_* 字段是内容寻址的派生键。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCallRecord {
    pub method: String,
    /// 请求原文（JSON-RPC request，含 id）。
    pub request_raw: String,
    /// 响应原文（JSON-RPC response，含 id）。
    pub response_raw: String,
    /// 请求到达时刻（epoch 微秒）。
    pub started_at_us: u64,
    /// 请求→响应耗时（微秒）。
    pub duration_us: u64,
    /// tools/call 专用匹配键：工具名 + 参数 canonical JSON。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<McpToolCallKey>,
    /// 响应是否为 JSON-RPC error 或 MCP isError。
    #[serde(default)]
    pub is_error: bool,
}

/// tools/call 的内容寻址键。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolCallKey {
    pub tool_name: String,
    /// 参数 canonical JSON（对象键排序、无空白）。
    pub canonical_args: String,
}

/// MCP 磁带元数据（v{N}.meta.json）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTapeMeta {
    pub session_id: String,
    pub version: u32,
    pub call_count: usize,
    pub created_at_us: u64,
}

/// `POST /internal/mcp/sessions/{id}/call` 的回放请求（shim 发起）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpReplayRequest {
    /// JSON-RPC 请求原文（含 id）。
    pub request_raw: String,
}

/// 回放响应：网关匹配到的响应原文（id 需由 shim 改写为请求实际 id）
/// 与回放时延。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpReplayResponse {
    pub response_raw: String,
    /// 回放前 shim 应等待的时延（毫秒，来自录制时长）。
    pub delay_ms: u64,
}

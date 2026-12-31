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
    /// 响应原文（JSON-RPC response，含 id；sse 形态取末事件）。
    pub response_raw: String,
    /// 请求到达时刻（epoch 微秒）。
    pub started_at_us: u64,
    /// 请求→响应耗时（微秒；sse 形态为首事件时延）。
    pub duration_us: u64,
    /// tools/call 专用匹配键：工具名 + 参数 canonical JSON。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<McpToolCallKey>,
    /// 响应是否为 JSON-RPC error 或 MCP isError。
    #[serde(default)]
    pub is_error: bool,
    /// Streamable HTTP 元数据（stdio 平面缺省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http: Option<McpHttpMeta>,
}

/// tools/call 的内容寻址键。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolCallKey {
    pub tool_name: String,
    /// 参数 canonical JSON（对象键排序、无空白）。
    pub canonical_args: String,
}

/// Streamable HTTP 传输的调用元数据（stdio 平面缺省）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpHttpMeta {
    /// 响应形态：json = 单体 JSON 响应；sse = 事件流响应。
    pub content_type: String,
    /// sse 响应的事件序列（data 为单条 JSON-RPC；delay_ms 为相对请求到达
    /// 的间隔，首事件即请求→响应时延）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<McpHttpEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpHttpEvent {
    pub data: String,
    pub delay_ms: u64,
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
/// 与回放时延；sse 形态携带事件序列供逐事件回放。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpReplayResponse {
    pub response_raw: String,
    /// 回放前 shim 应等待的时延（毫秒，来自录制时长）。
    pub delay_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http: Option<McpHttpMeta>,
}

/// 录制上游注册载荷：`PUT /internal/mcp/http/sessions/{id}/upstream`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpUpstreamInput {
    /// 真实 MCP server 的 Streamable HTTP endpoint（录制转发目标）。
    pub url: String,
}

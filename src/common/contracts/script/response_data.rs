use serde::{Deserialize, Serialize};

use crate::common::contracts::protocol::ToolCall;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedResponseData {
    pub chunks: Vec<RecordedChunk>,
    pub ttft_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tpot_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_duration_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    /// 请求到达网关的绝对时刻（epoch 微秒）；仅负载画像用，回放不消费。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_us: Option<u64>,
    /// 请求发出到上游流结束的总耗时（微秒）；仅负载画像用，回放不消费。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_duration_us: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedChunk {
    pub delta: String,
    pub ts_ms: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// 原始 SSE 帧 JSON（协议保真回放）：录制时存完整 chunk 载荷，
    /// 回放时原样输出（仅替换 id/model 字段），保证 finish_reason、
    /// role、usage 等协议字段不丢失。老磁带无此字段 → 回退重构路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

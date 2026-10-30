//! 负载画像 sidecar：AcTrail 行为观测的磁带存档形状。
//!
//! 时间轴约定：`t0_us` 为 trace 首事件绝对时刻（epoch 微秒），spans 内
//! `start_us` / `end_us` 为相对 t0 的偏移。字段全部松散解析（serde default），
//! 旧版 sidecar（无 agent_spans / tool_type）可无损读取。

use serde::{Deserialize, Serialize};

/// AcTrail 行为摘要存档（extract 产物，随磁带目录持久化）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSidecar {
    pub mode: String,
    #[serde(default)]
    pub trace_id: String,
    #[serde(default)]
    pub captured_at_us: u64,
    /// trace 首事件绝对时刻（epoch 微秒）。
    #[serde(default)]
    pub t0_us: u64,
    #[serde(default)]
    pub session_span_us: u64,
    #[serde(default)]
    pub llm_spans: Vec<SidecarSpan>,
    #[serde(default)]
    pub tool_spans: Vec<SidecarToolSpan>,
    #[serde(default)]
    pub agent_spans: Vec<SidecarAgentSpan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarSpan {
    pub start_us: u64,
    pub end_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarToolSpan {
    pub label: String,
    /// 工具种类（bash / git / node / …）；旧存档缺失时按 other 兜底。
    #[serde(default = "default_tool_type")]
    pub tool_type: String,
    pub start_us: u64,
    pub end_us: u64,
    #[serde(default)]
    pub duration_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarAgentSpan {
    /// root = 存活包络（并发统计用）；processing = 自身工作（解析/规划/编排，
    /// 即 LLM/tool 之外的残段）。阻塞等待不落盘：与 LLM/tool 片区间重合，
    /// 前端以泳道留白表达。
    pub kind: String,
    pub start_us: u64,
    pub end_us: u64,
}

fn default_tool_type() -> String {
    "other".to_string()
}

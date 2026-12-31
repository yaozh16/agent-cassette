//! 会话负载画像响应形状（`GET /internal/scripts/{id}/profile`）。
//!
//! 三个行为维度的合并结果：LLM 轮次（磁带节点）、tool 执行（AcTrail
//! sidecar）、agent 泳道（AcTrail 根进程 + 处理残段）。到达时刻缺失
//! （旧磁带）的条目照列明细，但不参与分位数/并发统计。

use serde::Serialize;

use super::sidecar::{SidecarAgentSpan, SidecarSpan};

/// 单指标分位数（样本不足时为 None）。
#[derive(Debug, Clone, Serialize)]
pub struct MetricQuantiles {
    pub p50: Option<f64>,
    pub p90: Option<f64>,
    pub p99: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionProfile {
    pub session_id: String,
    pub llm: LlmProfile,
    /// 录制侧 tool 维度（sidecar 缺失为 None → 前端显示空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolDim>,
    /// 录制侧时间线（泳道渲染源）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Timeline>,
    pub session: SessionStats,
    /// 三泳道时间归属（sidecar 缺失为 None）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Attribution>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmRound {
    pub seq: usize,
    pub model: Option<String>,
    pub arrived_at_us: Option<u64>,
    pub ttft_ms: u32,
    pub tpot_ms: Option<f64>,
    pub total_duration_us: Option<u64>,
    pub output_duration_us: Option<u64>,
    pub prompt_tokens: Option<u32>,
    pub cached_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub chunk_count: usize,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmProfile {
    /// 注意：rounds 为磁带节点现状（match_key 去重后），非原始请求次数。
    pub rounds: Vec<LlmRound>,
    pub totals: LlmTotals,
    pub quantiles: LlmQuantiles,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmTotals {
    pub rounds: usize,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub total_output_duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmQuantiles {
    pub ttft_ms: MetricQuantiles,
    pub tpot_ms: MetricQuantiles,
    pub total_duration_us: MetricQuantiles,
    pub inter_arrival_us: MetricQuantiles,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolDim {
    pub spans_count: usize,
    pub total_duration_ms: f64,
    pub quantiles: ToolQuantiles,
    /// 逐轮 tool 分组：按 sidecar llm_spans 作为轮边界归组。
    pub per_round: Vec<ToolRound>,
    /// 按工具种类聚合：次数 / 总时长 / 占比 / 均值。
    pub by_type: Vec<ToolTypeStat>,
    /// 被剔除的框架内部行为统计（不参与 spans_count / 分位数 / 种类聚合）。
    pub framework: FrameworkStat,
}

/// 框架内部行为统计：agent 阻塞等待 LLM 期间的后台执行（如文件监控
/// 触发的 git 调用）。根进程包络重归类不计入此处（agent 泳道的 root
/// 片即其表达）。
#[derive(Debug, Clone, Serialize, Default)]
pub struct FrameworkStat {
    pub spans_count: usize,
    pub total_duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolQuantiles {
    pub duration_ms: MetricQuantiles,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolRound {
    pub seq: usize,
    pub tools: Vec<ToolSpanStat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolSpanStat {
    pub label: String,
    pub tool_type: String,
    pub duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolTypeStat {
    pub tool_type: String,
    pub count: usize,
    pub total_ms: f64,
    /// 占 tool 总时长的比例（0~1）。
    pub share: f64,
    pub avg_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Timeline {
    pub t0_us: u64,
    pub session_span_us: u64,
    pub agent_spans: Vec<SidecarAgentSpan>,
    pub llm_spans: Vec<SidecarSpan>,
    pub tool_spans: Vec<TimelineToolSpan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineToolSpan {
    pub label: String,
    pub tool_type: String,
    pub start_us: u64,
    pub end_us: u64,
    pub duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionStats {
    /// 会话跨度（微秒）：LLM/tool/agent 三维度最早到达 → 最晚结束。
    pub span_us: Option<u64>,
    pub event_count: usize,
    pub concurrency: Concurrency,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Concurrency {
    /// 扫描线求得的最大并发数（同时在途的事件峰值）。
    pub max_overlap: usize,
    /// 与至少一个其他事件发生时间重叠的事件数。
    pub overlap_events: usize,
}

/// 三泳道时间归属：LLM 生成 / tool 执行 / agent 侧处理。
#[derive(Debug, Clone, Serialize)]
pub struct Attribution {
    pub llm_us: u64,
    pub tool_us: u64,
    pub agent_processing_us: u64,
    pub session_span_us: u64,
}

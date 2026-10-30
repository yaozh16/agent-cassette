//! actrailweb REST API 响应模型（松散解析：未知字段忽略，已知字段缺省容忍）。

use serde::Deserialize;

/// `GET /api/traces?name=...` 列表响应。
#[derive(Debug, Deserialize)]
pub struct TraceListResponse {
    pub traces: Vec<TraceSummary>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TraceSummary {
    pub id: u64,
    #[serde(default)]
    pub display_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub root_process_id: Option<u64>,
    /// epoch 毫秒。
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub completed_at: Option<u64>,
}

/// `GET /api/traces/{id}` 详情响应。
#[derive(Debug, Deserialize)]
pub struct TraceDetail {
    #[serde(default)]
    pub trace: TraceHeader,
    #[serde(default)]
    pub timeline: Vec<TimelineRow>,
    #[serde(default)]
    pub process_tree: Vec<ProcessEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct TraceHeader {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub root_process_id: Option<u64>,
    #[serde(default)]
    pub root_pid: Option<u64>,
    /// epoch 毫秒。
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub completed_at: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimelineRow {
    #[serde(default)]
    pub id: u64,
    /// epoch 毫秒。
    #[serde(default)]
    pub observed_at: u64,
    #[serde(default)]
    pub observed_at_unix_nanos: Option<String>,
    #[serde(default)]
    pub process_id: Option<u64>,
    #[serde(default)]
    pub lane: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub summary: String,
}

impl TimelineRow {
    /// epoch 微秒：优先亚毫秒精度的 nanos 字段，缺省回退毫秒换算。
    pub fn observed_at_us(&self) -> u64 {
        if let Some(nanos) = self
            .observed_at_unix_nanos
            .as_deref()
            .and_then(|raw| raw.parse::<u128>().ok())
        {
            (nanos / 1000) as u64
        } else {
            self.observed_at * 1000
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProcessEntry {
    #[serde(default)]
    pub process_id: u64,
    #[serde(default)]
    pub pid: Option<u64>,
    #[serde(default)]
    pub parent_process_id: Option<u64>,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub state: String,
}

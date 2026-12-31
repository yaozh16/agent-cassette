use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct TelemetryEvent {
    pub ts_us: u64,
    pub session_id: String,
    pub request_id: String,
    pub container: String,
    pub kind: String,
    pub detail: serde_json::Value,
    /// 服务组 id（默认组为 "default"），用于按组聚合。
    #[serde(default)]
    pub group: String,
}

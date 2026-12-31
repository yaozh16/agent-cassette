use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// VCR 磁带条目：一次外部交互的"指纹 → 完整响应"记录。
/// 请求侧仅入指纹与方法/路径（敏感头经 `drop_request_headers` 脱敏后仅存非敏感项，
/// 请求体永不落盘）；响应侧整体抄录（status/headers/body/timing）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcrEntry {
    /// fingerprint.rs 计算的请求指纹（sha256 hex）。
    pub fingerprint: String,
    pub method: String,
    /// 原始请求 path 与 query（回放诊断用；匹配只看 fingerprint）。
    pub path: String,
    #[serde(default)]
    pub query: String,
    /// 脱敏后的请求头（authorization 等已剔除；转发仍携带原始头）。
    #[serde(default)]
    pub request_headers: HashMap<String, String>,
    /// ---- 响应侧 ----
    pub status: u16,
    #[serde(default)]
    pub response_headers: HashMap<String, String>,
    /// 响应体（base64；二进制安全）。
    #[serde(default)]
    pub body_base64: String,
    /// 录制时上游耗时（毫秒）；时序回放延后，先仅作观测数据。
    #[serde(default)]
    pub timing_ms: u64,
    /// 请求到达网关的绝对时刻（epoch 微秒）；仅负载画像用，回放不消费。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_us: Option<u64>,
}

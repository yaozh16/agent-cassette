use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaultConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub heavy_tail_ms: u32,
    #[serde(default)]
    pub heavy_tail_prob: f64,
    #[serde(default)]
    pub mid_stream_after: Option<usize>,
    #[serde(default)]
    pub reset_after: Option<usize>,
    #[serde(default)]
    pub error_code: Option<String>,
}

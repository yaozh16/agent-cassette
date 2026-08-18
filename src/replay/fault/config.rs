use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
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

impl crate::common::config::Config for FaultConfig {}

impl Default for FaultConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            heavy_tail_ms: 0,
            heavy_tail_prob: 0.0,
            mid_stream_after: None,
            reset_after: None,
            error_code: None,
        }
    }
}

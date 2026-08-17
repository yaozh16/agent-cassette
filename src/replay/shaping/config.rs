use serde::{Deserialize, Serialize};

use super::model::config::ModelConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectConfig {
    pub ttft_ms: u32,
    pub tpot_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapingConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    pub direct: DirectConfig,
    pub model: ModelConfig,
}

fn default_mode() -> String {
    "direct".to_string()
}

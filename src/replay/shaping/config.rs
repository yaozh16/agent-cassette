use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::model::config::ModelConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectConfig {
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
}

fn default_ttft() -> u32 {
    50
}

fn default_tpot() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapingConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    pub direct: DirectConfig,
    pub model: ModelConfig,
}

fn default_mode() -> String {
    "direct".to_string()
}

impl crate::common::config::Config for DirectConfig {}
impl crate::common::config::Config for ShapingConfig {}

impl Default for DirectConfig {
    fn default() -> Self {
        Self {
            ttft_ms: default_ttft(),
            tpot_ms: default_tpot(),
        }
    }
}

impl Default for ShapingConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            direct: DirectConfig::default(),
            model: ModelConfig::default(),
        }
    }
}

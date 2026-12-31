//! Configuration fields and generated documentation for replay::shaping.

use schemars::JsonSchema;
use serde::Serialize;

use super::model::config::ModelConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectConfig {
    /// Delay before the first response chunk in milliseconds (time to first token).
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    /// Delay between subsequent response chunks in milliseconds (time per output token setting).
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
}

fn default_ttft() -> u32 {
    50
}

fn default_tpot() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapingConfig {
    /// Timing mode: direct = fixed delays, model = delays estimated from load and prefix length, recorded = original script timestamps. Probe behavior is configured separately under replay.probe.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Fixed chunk delays used by direct mode.
    pub direct: DirectConfig,
    /// Latency model parameters used by model mode.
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

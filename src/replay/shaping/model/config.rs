//! Configuration fields and generated documentation for replay::shaping::model.

use schemars::JsonSchema;
use serde::Serialize;

use super::super::config::DirectConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueConfig {
    /// Concurrency threshold above which the model increases first-chunk latency. This models delay and does not reject requests.
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    100
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KvConfig {
    /// Simulated KV cache hit fraction from 0.0 to 1.0. Higher values reduce first-chunk latency. Values are clamped to this range.
    #[serde(default)]
    pub cache_hit_rate: f64,
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrefixConfig {
    /// Prefix processing rate in tokens per millisecond. Prefix length divided by this rate adds to first-chunk latency. The effective minimum is 0.001.
    #[serde(default = "default_tokens_per_ms")]
    pub tokens_per_ms: f64,
}

fn default_tokens_per_ms() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PdConfig {
    /// Simulate separate prefill and decode stages. When enabled, base first-chunk latency increases by 50% and the inter-chunk delay is halved.
    #[serde(default)]
    pub separated: bool,
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    /// Base first-chunk and inter-chunk delays before model adjustments.
    pub base: DirectConfig,
    /// Concurrency-dependent first-chunk delay model.
    pub queue: QueueConfig,
    /// KV cache effect on first-chunk delay.
    pub kv: KvConfig,
    /// Prefix processing effect on first-chunk delay.
    pub prefix: PrefixConfig,
    /// Prefill and decode separation model.
    pub pd: PdConfig,
}

impl crate::common::config::Config for QueueConfig {}
impl crate::common::config::Config for KvConfig {}
impl crate::common::config::Config for PrefixConfig {}
impl crate::common::config::Config for PdConfig {}
impl crate::common::config::Config for ModelConfig {}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            limit: default_limit(),
        }
    }
}

impl Default for KvConfig {
    fn default() -> Self {
        Self {
            cache_hit_rate: 0.0,
        }
    }
}

impl Default for PrefixConfig {
    fn default() -> Self {
        Self {
            tokens_per_ms: default_tokens_per_ms(),
        }
    }
}

impl Default for PdConfig {
    fn default() -> Self {
        Self { separated: false }
    }
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            base: DirectConfig::default(),
            queue: QueueConfig::default(),
            kv: KvConfig::default(),
            prefix: PrefixConfig::default(),
            pd: PdConfig::default(),
        }
    }
}

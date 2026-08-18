use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::super::config::DirectConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueConfig {
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KvConfig {
    #[serde(default)]
    pub cache_hit_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrefixConfig {
    #[serde(default = "default_tokens_per_ms")]
    pub tokens_per_ms: f64,
}

fn default_tokens_per_ms() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PdConfig {
    #[serde(default)]
    pub separated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    pub base: DirectConfig,
    pub queue: QueueConfig,
    pub kv: KvConfig,
    pub prefix: PrefixConfig,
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

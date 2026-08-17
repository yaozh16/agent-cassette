use serde::{Deserialize, Serialize};

use super::super::config::DirectConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueConfig {
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KvConfig {
    #[serde(default)]
    pub cache_hit_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefixConfig {
    #[serde(default = "default_tokens_per_ms")]
    pub tokens_per_ms: f64,
}

fn default_tokens_per_ms() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdConfig {
    #[serde(default)]
    pub separated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub base: DirectConfig,
    pub queue: QueueConfig,
    pub kv: KvConfig,
    pub prefix: PrefixConfig,
    pub pd: PdConfig,
}

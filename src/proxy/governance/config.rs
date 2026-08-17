use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GovernanceConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_rate")]
    pub rate_per_sec: u64,
    #[serde(default = "default_burst")]
    pub burst: u64,
}

fn default_rate() -> u64 {
    10
}

fn default_burst() -> u64 {
    20
}

use serde::{Deserialize, Serialize};

use super::fault::config::FaultConfig;
use super::matcher::config::MatcherConfig;
use super::shaping::config::ShapingConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayConfig {
    pub matcher: MatcherConfig,
    pub shaping: ShapingConfig,
    pub fault: FaultConfig,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

fn default_seed() -> u64 {
    42
}

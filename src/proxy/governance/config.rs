use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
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

impl crate::common::config::Config for GovernanceConfig {
    fn validate(&self) -> Result<()> {
        if self.enabled && self.rate_per_sec == 0 {
            return Err(crate::common::helpers::error::Error::Invalid(
                "proxy.governance.rate_per_sec must be > 0 when enabled".into(),
            ));
        }
        Ok(())
    }
}

impl Default for GovernanceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            rate_per_sec: default_rate(),
            burst: default_burst(),
        }
    }
}

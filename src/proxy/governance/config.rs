//! Configuration fields and generated documentation for proxy::governance.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GovernanceConfig {
    /// Enable request rate limiting using a shared token bucket.
    #[serde(default)]
    pub enabled: bool,
    /// Token refill rate in requests per second. Must be greater than zero when enabled.
    #[serde(default = "default_rate")]
    pub rate_per_sec: u64,
    /// Maximum token bucket capacity in requests, including the initial burst.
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

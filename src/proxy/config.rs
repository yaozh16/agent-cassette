use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

use super::account::config::AccountConfig;
use super::forward::config::ForwardConfig;
use super::governance::config::GovernanceConfig;
use super::provider::config::ProviderConfig;
use super::telemetry::config::ProxyTelemetryConfig;
use super::trajectory::config::TrajectoryConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyConfig {
    pub forward: ForwardConfig,
    pub governance: GovernanceConfig,
    pub account: AccountConfig,
    pub provider: ProviderConfig,
    pub trajectory: TrajectoryConfig,
    pub telemetry: ProxyTelemetryConfig,
}

impl crate::common::config::Config for ProxyConfig {
    fn validate(&self) -> Result<()> {
        self.provider.validate()?;
        self.governance.validate()?;
        Ok(())
    }
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            forward: Default::default(),
            governance: Default::default(),
            account: Default::default(),
            provider: Default::default(),
            telemetry: Default::default(),
            trajectory: Default::default(),
        }
    }
}

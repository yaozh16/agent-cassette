//! Configuration fields and generated documentation for proxy.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

use super::account::config::AccountConfig;
use super::forward::config::ForwardConfig;
use super::governance::config::GovernanceConfig;
use super::provider::config::ProviderConfig;
use super::telemetry::config::ProxyTelemetryConfig;
use super::trajectory::config::TrajectoryConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyConfig {
    /// Forwarding and recording settings.
    pub forward: ForwardConfig,
    /// Request rate limiting settings.
    pub governance: GovernanceConfig,
    /// Upstream account settings. Reserved for future configuration.
    #[serde(default)]
    pub account: AccountConfig,
    /// First-start upstream registration settings.
    pub provider: ProviderConfig,
    /// Request trajectory settings. Reserved for future configuration.
    #[serde(default)]
    pub trajectory: TrajectoryConfig,
    /// Forwarding telemetry settings. Reserved for future configuration.
    #[serde(default)]
    pub telemetry: ProxyTelemetryConfig,
}

impl crate::common::config::Config for ProxyConfig {
    fn summary() -> &'static str {
        "real forward service: upstream-backed provider adapters, governance, trajectory, probe timing"
    }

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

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
    #[serde(default)]
    pub account: AccountConfig,
    pub provider: ProviderConfig,
    #[serde(default)]
    pub trajectory: TrajectoryConfig,
    #[serde(default)]
    pub telemetry: ProxyTelemetryConfig,
}

impl crate::common::config::Config for ProxyConfig {
    fn summary() -> &'static str {
        "real forward service: upstream-backed provider adapters, governance, trajectory, probe timing"
    }

    fn example() -> &'static str {
        "[proxy.provider]\nprovider = \"<provider-name>\"\nmodel = \"<model-id>\"\napi_base = \"https://provider.example/v1\"\napi_key_env = \"PROVIDER_API_KEY\""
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

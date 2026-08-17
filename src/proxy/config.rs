use serde::{Deserialize, Serialize};

use super::account::config::AccountConfig;
use super::forward::config::ForwardConfig;
use super::governance::config::GovernanceConfig;
use super::provider::config::ProviderConfig;
use super::telemetry::config::ProxyTelemetryConfig;
use super::trajectory::config::TrajectoryConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyConfig {
    pub forward: ForwardConfig,
    pub governance: GovernanceConfig,
    pub account: AccountConfig,
    pub provider: ProviderConfig,
    pub trajectory: TrajectoryConfig,
    pub telemetry: ProxyTelemetryConfig,
}

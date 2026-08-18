use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

use super::auth::config::AuthConfig;
use super::control::config::ControlConfig;
use super::protocol::config::ProtocolConfig;
use super::router::config::RouterConfig;
use super::telemetry::config::EdgeTelemetryConfig;
use super::transport::config::TransportConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GatewayConfig {
    pub transport: TransportConfig,
    pub protocol: ProtocolConfig,
    pub router: RouterConfig,
    pub auth: AuthConfig,
    pub control: ControlConfig,
    pub telemetry: EdgeTelemetryConfig,
}

impl crate::common::config::Config for GatewayConfig {
    fn validate(&self) -> Result<()> {
        self.transport.validate()?;
        self.router.validate()?;
        Ok(())
    }
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            transport: Default::default(),
            protocol: Default::default(),
            router: Default::default(),
            auth: Default::default(),
            control: Default::default(),
            telemetry: Default::default(),
        }
    }
}

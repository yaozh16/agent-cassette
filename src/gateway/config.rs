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
    #[serde(default)]
    pub protocol: ProtocolConfig,
    pub router: RouterConfig,
    pub auth: AuthConfig,
    #[serde(default)]
    pub control: ControlConfig,
    #[serde(default)]
    pub telemetry: EdgeTelemetryConfig,
}

impl crate::common::config::Config for GatewayConfig {
    fn summary() -> &'static str {
        "unified gateway: HTTP/HTTPS listening, protocol parsing, auth/rate-limit, mode routing"
    }

    fn example() -> &'static str {
        "[gateway.transport]\nlisten_addr = \"127.0.0.1:8080\""
    }

    fn validate(&self) -> Result<()> {
        self.transport
            .validate()
            .map_err(|error| error.within_configuration("transport"))?;
        self.router
            .validate()
            .map_err(|error| error.within_configuration("router"))?;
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

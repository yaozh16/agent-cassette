//! Configuration fields and generated documentation for gateway.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

use super::auth::config::AuthConfig;
use super::control::config::ControlConfig;
use super::protocol::config::ProtocolConfig;
use super::router::config::RouterConfig;
use super::telemetry::config::EdgeTelemetryConfig;
use super::transport::config::TransportConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GatewayConfig {
    /// HTTP listener and TLS settings.
    pub transport: TransportConfig,
    /// Gateway protocol settings. Reserved for future configuration.
    #[serde(default)]
    pub protocol: ProtocolConfig,
    /// Default request mode and endpoint switches.
    pub router: RouterConfig,
    /// Gateway authentication settings.
    pub auth: AuthConfig,
    /// Gateway control endpoint settings. Reserved for future configuration.
    #[serde(default)]
    pub control: ControlConfig,
    /// Gateway telemetry settings. Reserved for future configuration.
    #[serde(default)]
    pub telemetry: EdgeTelemetryConfig,
}

impl crate::common::config::Config for GatewayConfig {
    fn summary() -> &'static str {
        "unified gateway: HTTP/HTTPS listening, protocol parsing, auth/rate-limit, mode routing"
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

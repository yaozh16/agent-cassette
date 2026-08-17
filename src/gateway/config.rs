use serde::{Deserialize, Serialize};

use super::auth::config::AuthConfig;
use super::control::config::ControlConfig;
use super::protocol::config::ProtocolConfig;
use super::router::config::RouterConfig;
use super::telemetry::config::EdgeTelemetryConfig;
use super::transport::config::TransportConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayConfig {
    pub transport: TransportConfig,
    pub protocol: ProtocolConfig,
    pub router: RouterConfig,
    pub auth: AuthConfig,
    pub control: ControlConfig,
    pub telemetry: EdgeTelemetryConfig,
}

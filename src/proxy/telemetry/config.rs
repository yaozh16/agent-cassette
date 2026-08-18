use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyTelemetryConfig {}

impl crate::common::config::Config for ProxyTelemetryConfig {}

impl Default for ProxyTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

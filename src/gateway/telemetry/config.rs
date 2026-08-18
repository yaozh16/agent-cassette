use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EdgeTelemetryConfig {}

impl crate::common::config::Config for EdgeTelemetryConfig {}

impl Default for EdgeTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

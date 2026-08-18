use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayTelemetryConfig {}

impl crate::common::config::Config for ReplayTelemetryConfig {}

impl Default for ReplayTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecorderTelemetryConfig {}

impl crate::common::config::Config for RecorderTelemetryConfig {}

impl Default for RecorderTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

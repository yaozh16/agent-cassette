use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayTelemetryConfig {}

impl crate::common::config::Config for ReplayTelemetryConfig {}

impl Default for ReplayTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

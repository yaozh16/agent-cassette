use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 接入打点参数（当前无配置项）。
pub struct EdgeTelemetryConfig {}

impl crate::common::config::Config for EdgeTelemetryConfig {}

impl Default for EdgeTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

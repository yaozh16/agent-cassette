use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 录制打点参数（当前无配置项）。
pub struct RecorderTelemetryConfig {}

impl crate::common::config::Config for RecorderTelemetryConfig {}

impl Default for RecorderTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 转发打点参数（当前无配置项）。
pub struct ProxyTelemetryConfig {}

impl crate::common::config::Config for ProxyTelemetryConfig {}

impl Default for ProxyTelemetryConfig {
    fn default() -> Self {
        Self {}
    }
}

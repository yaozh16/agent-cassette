use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 轨迹观测参数（当前无配置项）。
pub struct TrajectoryConfig {}

impl crate::common::config::Config for TrajectoryConfig {}

impl Default for TrajectoryConfig {
    fn default() -> Self {
        Self {}
    }
}

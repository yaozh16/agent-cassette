use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 接入控制面参数（当前无配置项）。
pub struct ControlConfig {}

impl crate::common::config::Config for ControlConfig {}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {}
    }
}

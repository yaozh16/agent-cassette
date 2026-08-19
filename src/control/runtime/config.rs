use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 运行控制面参数（当前无配置项）。
pub struct RuntimeControlConfig {}

impl crate::common::config::Config for RuntimeControlConfig {}

impl Default for RuntimeControlConfig {
    fn default() -> Self {
        Self {}
    }
}

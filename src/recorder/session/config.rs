use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 会话录制参数（当前无配置项）。
pub struct SessionConfig {}

impl crate::common::config::Config for SessionConfig {}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {}
    }
}

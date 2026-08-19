use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 剧本版本管理参数（当前无配置项）。
pub struct VersionConfig {}

impl crate::common::config::Config for VersionConfig {}

impl Default for VersionConfig {
    fn default() -> Self {
        Self {}
    }
}

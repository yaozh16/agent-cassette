use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 剧本构建参数（当前无配置项）。
pub struct BuilderConfig {}

impl crate::common::config::Config for BuilderConfig {}

impl Default for BuilderConfig {
    fn default() -> Self {
        Self {}
    }
}

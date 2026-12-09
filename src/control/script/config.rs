use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 剧本管理面参数（当前无配置项）。
pub struct ScriptControlConfig {}

impl crate::common::config::Config for ScriptControlConfig {}

impl Default for ScriptControlConfig {
    fn default() -> Self {
        Self {}
    }
}

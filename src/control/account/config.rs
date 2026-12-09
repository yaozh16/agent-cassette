use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 账号管理面参数（当前无配置项）。
pub struct AccountControlConfig {}

impl crate::common::config::Config for AccountControlConfig {}

impl Default for AccountControlConfig {
    fn default() -> Self {
        Self {}
    }
}

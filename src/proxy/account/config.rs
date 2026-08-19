use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 账号池参数（当前无配置项）：当前为单账号直连。
pub struct AccountConfig {}

impl crate::common::config::Config for AccountConfig {}

impl Default for AccountConfig {
    fn default() -> Self {
        Self {}
    }
}

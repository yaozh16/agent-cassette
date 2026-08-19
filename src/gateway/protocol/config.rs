use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 协议适配参数（当前无配置项）：当前仅 OpenAI chat completions。
pub struct ProtocolConfig {}

impl crate::common::config::Config for ProtocolConfig {}

impl Default for ProtocolConfig {
    fn default() -> Self {
        Self {}
    }
}

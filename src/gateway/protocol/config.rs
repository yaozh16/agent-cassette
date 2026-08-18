use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtocolConfig {}

impl crate::common::config::Config for ProtocolConfig {}

impl Default for ProtocolConfig {
    fn default() -> Self {
        Self {}
    }
}

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountConfig {}

impl crate::common::config::Config for AccountConfig {}

impl Default for AccountConfig {
    fn default() -> Self {
        Self {}
    }
}

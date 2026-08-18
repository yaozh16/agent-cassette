use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionConfig {}

impl crate::common::config::Config for SessionConfig {}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {}
    }
}

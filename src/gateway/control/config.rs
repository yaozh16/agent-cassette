use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlConfig {}

impl crate::common::config::Config for ControlConfig {}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {}
    }
}

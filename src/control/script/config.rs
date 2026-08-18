use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptControlConfig {}

impl crate::common::config::Config for ScriptControlConfig {}

impl Default for ScriptControlConfig {
    fn default() -> Self {
        Self {}
    }
}

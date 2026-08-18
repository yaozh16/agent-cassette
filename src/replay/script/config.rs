use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptLoaderConfig {}

impl crate::common::config::Config for ScriptLoaderConfig {}

impl Default for ScriptLoaderConfig {
    fn default() -> Self {
        Self {}
    }
}

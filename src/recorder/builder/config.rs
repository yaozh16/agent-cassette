use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BuilderConfig {}

impl crate::common::config::Config for BuilderConfig {}

impl Default for BuilderConfig {
    fn default() -> Self {
        Self {}
    }
}

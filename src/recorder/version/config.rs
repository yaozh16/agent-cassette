use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VersionConfig {}

impl crate::common::config::Config for VersionConfig {}

impl Default for VersionConfig {
    fn default() -> Self {
        Self {}
    }
}

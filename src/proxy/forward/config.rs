use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForwardConfig {
    #[serde(default)]
    pub recording: bool,
}

impl crate::common::config::Config for ForwardConfig {}

impl Default for ForwardConfig {
    fn default() -> Self {
        Self { recording: false }
    }
}

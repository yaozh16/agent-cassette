use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrimConfig {
    #[serde(default)]
    pub allow_tools: Vec<String>,
}

impl crate::common::config::Config for TrimConfig {}

impl Default for TrimConfig {
    fn default() -> Self {
        Self {
            allow_tools: Vec::new(),
        }
    }
}

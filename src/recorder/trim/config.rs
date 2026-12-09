//! Configuration fields and generated documentation for recorder::trim.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrimConfig {
    /// Tool names to retain in recorded scripts. An empty list keeps all tool calls.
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

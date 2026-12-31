//! Configuration fields and generated documentation for proxy::forward.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForwardConfig {
    /// Record forwarded requests and responses into scripts when enabled.
    #[serde(default)]
    pub recording: bool,
}

impl crate::common::config::Config for ForwardConfig {}

impl Default for ForwardConfig {
    fn default() -> Self {
        Self { recording: false }
    }
}

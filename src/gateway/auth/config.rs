//! Configuration fields and generated documentation for gateway::auth.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuthConfig {
    /// Authentication switch. Not implemented yet.
    #[serde(default)]
    pub enabled: bool,
}

impl crate::common::config::Config for AuthConfig {}

impl Default for AuthConfig {
    fn default() -> Self {
        Self { enabled: false }
    }
}

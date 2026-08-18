use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuthConfig {
    #[serde(default)]
    pub enabled: bool,
}

impl crate::common::config::Config for AuthConfig {}

impl Default for AuthConfig {
    fn default() -> Self {
        Self { enabled: false }
    }
}

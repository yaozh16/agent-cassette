use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormatterConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
}

fn default_provider() -> String {
    "openai".to_string()
}

impl crate::common::config::Config for FormatterConfig {}

impl Default for FormatterConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
        }
    }
}

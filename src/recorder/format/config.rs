//! Configuration fields and generated documentation for recorder::format.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormatterConfig {
    /// Script formatter: openai = OpenAI format (default), anthropic = Anthropic format, custom = custom format. Other values use the OpenAI formatter.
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

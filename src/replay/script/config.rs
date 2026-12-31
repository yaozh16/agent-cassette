use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptLoaderConfig {}

impl crate::common::config::Config for ScriptLoaderConfig {}

impl Default for ScriptLoaderConfig {
    fn default() -> Self {
        Self {}
    }
}

//! Configuration fields and generated documentation for recorder::session.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 会话录制参数。
pub struct SessionConfig {
    /// Keep the original LLM request in script metadata when enabled. Disabled by default.
    #[serde(default)]
    pub retain_request_raw: bool,
}

impl crate::common::config::Config for SessionConfig {}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            retain_request_raw: false,
        }
    }
}

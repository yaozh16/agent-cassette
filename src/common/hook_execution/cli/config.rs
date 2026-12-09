//! Configuration fields and generated documentation for common::hook_execution::cli.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CliExecuteConfig {
    /// Allow CLI hook execution when enabled.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Maximum duration of each hook process in milliseconds. Must be greater than zero.
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Allowed executable names or paths, matched exactly. An empty list allows any program.
    #[serde(default)]
    pub allowed_programs: Vec<String>,
}

impl Default for CliExecuteConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled(),
            timeout_ms: default_timeout_ms(),
            allowed_programs: Vec::new(),
        }
    }
}

const fn default_enabled() -> bool {
    true
}

const fn default_timeout_ms() -> u64 {
    30_000
}

//! Configuration fields and generated documentation for control.

use schemars::JsonSchema;
use serde::Serialize;

use super::account::config::AccountControlConfig;
use super::runtime::config::RuntimeControlConfig;
use super::script::config::ScriptControlConfig;
use super::state::config::ControlStateConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlConfig {
    /// Runtime policy control settings. Reserved for future configuration.
    #[serde(default)]
    pub runtime: RuntimeControlConfig,
    /// Script control settings. Reserved for future configuration.
    #[serde(default)]
    pub script: ScriptControlConfig,
    /// Account control settings. Reserved for future configuration.
    #[serde(default)]
    pub account: AccountControlConfig,
    /// Persistent control state settings.
    #[serde(default)]
    pub state: ControlStateConfig,
}

impl crate::common::config::Config for ControlConfig {
    fn summary() -> &'static str {
        "control planes: runtime / script / account / state"
    }
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {
            runtime: Default::default(),
            script: Default::default(),
            account: Default::default(),
            state: Default::default(),
        }
    }
}

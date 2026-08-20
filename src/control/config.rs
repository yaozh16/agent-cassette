use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::account::config::AccountControlConfig;
use super::runtime::config::RuntimeControlConfig;
use super::script::config::ScriptControlConfig;
use super::state::config::ControlStateConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlConfig {
    #[serde(default)]
    pub runtime: RuntimeControlConfig,
    #[serde(default)]
    pub script: ScriptControlConfig,
    #[serde(default)]
    pub account: AccountControlConfig,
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

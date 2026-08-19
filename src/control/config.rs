use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::account::config::AccountControlConfig;
use super::runtime::config::RuntimeControlConfig;
use super::script::config::ScriptControlConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlConfig {
    #[serde(default)]
    pub runtime: RuntimeControlConfig,
    #[serde(default)]
    pub script: ScriptControlConfig,
    #[serde(default)]
    pub account: AccountControlConfig,
}

impl crate::common::config::Config for ControlConfig {
    fn summary() -> &'static str {
        "control planes: runtime / script / account (reserved placeholders)"
    }
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {
            runtime: Default::default(),
            script: Default::default(),
            account: Default::default(),
        }
    }
}

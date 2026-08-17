use serde::{Deserialize, Serialize};

use super::account::config::AccountControlConfig;
use super::runtime::config::RuntimeControlConfig;
use super::script::config::ScriptControlConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlConfig {
    pub runtime: RuntimeControlConfig,
    pub script: ScriptControlConfig,
    pub account: AccountControlConfig,
}

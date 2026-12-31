//! Configuration fields and generated documentation for replay::hook.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;
use crate::common::hook_execution::HookExecutionConfig;

#[derive(Debug, Clone, Default, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayHookConfig {
    /// Hook execution settings during replay.
    #[serde(default)]
    pub execution: HookExecutionConfig,
}

impl ReplayHookConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        self.execution.validate()
    }
}

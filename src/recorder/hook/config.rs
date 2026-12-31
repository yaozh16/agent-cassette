//! Configuration fields and generated documentation for recorder::hook.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;
use crate::common::hook_execution::HookExecutionConfig;

use super::store::ScheduledHookStoreConfig;

#[derive(Debug, Clone, Default, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecorderHookConfig {
    /// Hook execution settings during recording.
    #[serde(default)]
    pub execution: HookExecutionConfig,
    /// Persistent scheduled hook plan storage.
    #[serde(default)]
    pub store: ScheduledHookStoreConfig,
}

impl RecorderHookConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        self.execution.validate()?;
        self.store.validate()
    }
}

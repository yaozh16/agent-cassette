use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;
use crate::common::hook_execution::HookExecutionConfig;

use super::store::ScheduledHookStoreConfig;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecorderHookConfig {
    #[serde(default)]
    pub execution: HookExecutionConfig,
    #[serde(default)]
    pub store: ScheduledHookStoreConfig,
}

impl RecorderHookConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        self.execution.validate()?;
        self.store.validate()
    }
}

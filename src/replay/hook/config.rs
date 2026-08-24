use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;
use crate::common::hook_execution::HookExecutionConfig;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayHookConfig {
    #[serde(default)]
    pub execution: HookExecutionConfig,
}

impl ReplayHookConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        self.execution.validate()
    }
}

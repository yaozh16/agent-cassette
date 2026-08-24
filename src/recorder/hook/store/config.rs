use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduledHookStoreConfig {
    #[serde(default = "default_path")]
    pub path: PathBuf,
}

impl Default for ScheduledHookStoreConfig {
    fn default() -> Self {
        Self {
            path: default_path(),
        }
    }
}

impl ScheduledHookStoreConfig {
    pub(in crate::recorder::hook) fn validate(&self) -> Result<()> {
        if self.path.as_os_str().is_empty() {
            return Err(Error::Invalid(
                "recorder.hook.store.path must not be empty".to_string(),
            ));
        }
        Ok(())
    }

    pub(crate) fn resolve_paths(
        &self,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Self {
        Self {
            path: directory.resolve(&self.path),
        }
    }
}

fn default_path() -> PathBuf {
    PathBuf::from("data/hook-plans.json")
}

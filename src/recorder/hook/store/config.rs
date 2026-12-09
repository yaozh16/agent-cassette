//! Configuration fields and generated documentation for recorder::hook::store.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::{Error, Result};

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduledHookStoreConfig {
    /// Scheduled hook plan JSON file, relative to operation_directory.root.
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

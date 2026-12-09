//! Configuration fields and generated documentation for script_store.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptStoreConfig {
    /// Shared script storage directory, relative to operation_directory.root.
    #[serde(default = "default_root")]
    pub root: PathBuf,
}

fn default_root() -> PathBuf {
    PathBuf::from("data/scripts")
}

impl crate::common::config::Config for ScriptStoreConfig {
    fn summary() -> &'static str {
        "script store: versioned file storage and metadata"
    }

    fn validate(&self) -> Result<()> {
        if self.root.as_os_str().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "script_store.root must not be empty".into(),
            ));
        }
        Ok(())
    }
}

impl ScriptStoreConfig {
    pub fn resolve_paths(
        &self,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Self {
        Self {
            root: directory.resolve(&self.root),
        }
    }
}

impl Default for ScriptStoreConfig {
    fn default() -> Self {
        Self {
            root: default_root(),
        }
    }
}

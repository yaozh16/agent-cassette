use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptStoreConfig {
    pub root: PathBuf,
}

impl crate::common::config::Config for ScriptStoreConfig {
    fn validate(&self) -> Result<()> {
        if self.root.as_os_str().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "script_store.root must not be empty".into(),
            ));
        }
        Ok(())
    }
}

impl Default for ScriptStoreConfig {
    fn default() -> Self {
        Self {
            root: std::path::PathBuf::new(),
        }
    }
}

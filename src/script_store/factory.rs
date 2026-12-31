use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::{FileScriptStore, ScriptStore, ScriptStoreConfig};

pub fn create_store(cfg: &ScriptStoreConfig) -> Result<Arc<dyn ScriptStore>> {
    FileScriptStore::open(cfg)
}

pub fn create_store_in(
    cfg: &ScriptStoreConfig,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Result<Arc<dyn ScriptStore>> {
    FileScriptStore::open(&cfg.resolve_paths(directory))
}

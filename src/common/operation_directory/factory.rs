use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::{OperationDirectory, OperationDirectoryConfig};

pub fn create_operation_directory(
    config: &OperationDirectoryConfig,
) -> Result<Arc<OperationDirectory>> {
    let root = if config.root.is_absolute() {
        config.root.clone()
    } else {
        std::env::current_dir()?.join(&config.root)
    };
    std::fs::create_dir_all(&root)?;
    Ok(Arc::new(OperationDirectory::new(root.canonicalize()?)))
}

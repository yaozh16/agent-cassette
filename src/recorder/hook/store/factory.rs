use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::{file::FileScheduledHookStore, ScheduledHookStore, ScheduledHookStoreConfig};

pub fn create_scheduled_hook_store(
    config: &ScheduledHookStoreConfig,
) -> Result<Arc<dyn ScheduledHookStore>> {
    FileScheduledHookStore::open(config)
}

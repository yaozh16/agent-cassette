use crate::common::helpers::error::{Error, Result};
use crate::script_store::ScriptStore;

pub struct VersionManager;

impl VersionManager {
    pub fn new() -> Self {
        Self
    }

    pub fn next_version(&self, id: &str, store: &dyn ScriptStore) -> Result<u32> {
        match store.latest_version(id) {
            Ok(v) => Ok(v + 1),
            Err(Error::NotFound(_)) => Ok(1),
            Err(e) => Err(e),
        }
    }
}

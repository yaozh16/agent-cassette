use crate::common::helpers::error::Result;
use crate::recorder::version::VersionManager;
use crate::script_store::ScriptStore;

pub fn next_version(id: &str, store: &dyn ScriptStore) -> Result<u32> {
    VersionManager::new().next_version(id, store)
}

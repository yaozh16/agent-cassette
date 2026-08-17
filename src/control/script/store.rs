use std::sync::Arc;

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::Result;
use crate::script_store::ScriptStore;

/// 剧本仓库读写访问（依赖 script_store 接口）。
pub struct StoreAccess {
    store: Arc<dyn ScriptStore>,
}

impl StoreAccess {
    pub fn new(store: Arc<dyn ScriptStore>) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &Arc<dyn ScriptStore> {
        &self.store
    }

    pub fn list(&self) -> Result<Vec<ScriptMeta>> {
        self.store.list_meta()
    }

    pub fn put(&self, script: Script) -> Result<()> {
        self.store.put_script(&script)
    }

    pub fn get(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.store.get_script(id, version)
    }
}

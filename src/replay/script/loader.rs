use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;
use crate::script_store::ScriptStore;

pub struct ScriptLoader {
    store: Arc<dyn ScriptStore>,
    cache: Arc<RwLock<HashMap<String, Arc<Script>>>>,
}

impl ScriptLoader {
    pub fn new(store: Arc<dyn ScriptStore>) -> Self {
        Self {
            store,
            cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn load_latest(&self, id: &str) -> Result<Arc<Script>> {
        if let Some(script) = self.cache.read().ok().and_then(|c| c.get(id).cloned()) {
            return Ok(script);
        }
        let script = Arc::new(self.store.get_script(id, None)?);
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(id.to_string(), Arc::clone(&script));
        }
        Ok(script)
    }

    pub fn list_ids(&self) -> Result<Vec<String>> {
        Ok(self.store.list_meta()?.into_iter().map(|m| m.id).collect())
    }

    /// 剧本集合指纹（id + 最新版本），用于全局索引失效检测。
    pub fn fingerprint(&self) -> Result<Vec<(String, u32)>> {
        Ok(self
            .store
            .list_meta()?
            .into_iter()
            .map(|m| (m.id, m.version))
            .collect())
    }

    pub fn invalidate(&self, id: &str) {
        if let Ok(mut cache) = self.cache.write() {
            cache.remove(id);
        }
    }

    /// 就地更新缓存条目（录制追加节点后由回放引擎调用，免磁盘重读）。
    pub fn update_cache(&self, script: Arc<Script>) {
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(script.meta.id.clone(), script);
        }
    }
}

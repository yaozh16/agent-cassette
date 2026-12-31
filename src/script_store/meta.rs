use std::collections::HashMap;

use crate::common::contracts::script::ScriptMeta;

/// 剧本元数据与版本索引（内存视图，启动时由文件系统重建）。
#[derive(Debug, Clone, Default)]
pub struct MetaIndex {
    map: HashMap<String, ScriptMeta>,
}

impl MetaIndex {
    pub fn upsert(&mut self, meta: ScriptMeta) {
        let id = meta.id.clone();
        let replace = match self.map.get(&id) {
            Some(cur) => meta.version >= cur.version,
            None => true,
        };
        if replace {
            self.map.insert(id, meta);
        }
    }

    pub fn latest_version(&self, id: &str) -> u32 {
        self.map.get(id).map(|m| m.version).unwrap_or(0)
    }

    pub fn list(&self) -> Vec<ScriptMeta> {
        let mut metas: Vec<ScriptMeta> = self.map.values().cloned().collect();
        metas.sort_by(|a, b| a.id.cmp(&b.id));
        metas
    }

    pub fn remove(&mut self, id: &str) {
        self.map.remove(id);
    }
}

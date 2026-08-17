use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::{Error, Result};

use super::config::ScriptStoreConfig;
use super::meta::MetaIndex;
use super::ScriptStore;

pub struct FileScriptStore {
    root: PathBuf,
    index: Arc<RwLock<MetaIndex>>,
}

impl FileScriptStore {
    pub fn open(cfg: &ScriptStoreConfig) -> Result<Arc<dyn ScriptStore>> {
        fs::create_dir_all(&cfg.root)?;
        let store = Self {
            root: cfg.root.clone(),
            index: Arc::new(RwLock::new(MetaIndex::default())),
        };
        store.rebuild_index()?;
        Ok(Arc::new(store))
    }

    fn script_path(&self, id: &str, version: u32) -> PathBuf {
        self.root.join(id).join(format!("v{version}.json"))
    }

    fn rebuild_index(&self) -> Result<()> {
        let mut metas = Vec::new();
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            for file in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = file.path();
                if path.extension().map(|e| e == "json").unwrap_or(false) {
                    if let Ok(data) = fs::read(&path) {
                        if let Ok(script) = serde_json::from_slice::<Script>(&data) {
                            metas.push(script.meta);
                        }
                    }
                }
            }
        }
        let mut index = self.index.write().map_err(lock_err)?;
        for meta in metas {
            index.upsert(meta);
        }
        Ok(())
    }
}

fn lock_err<E>(_e: E) -> Error {
    Error::Internal("script store lock poisoned".into())
}

impl ScriptStore for FileScriptStore {
    fn put_script(&self, script: &Script) -> Result<()> {
        let mut script = script.clone();
        script.meta.node_count = script.nodes.len();
        let id = &script.meta.id;
        crate::common::helpers::validate_id(id)?;
        if id.is_empty() {
            return Err(Error::Invalid("script id is empty".into()));
        }
        let path = self.script_path(id, script.meta.version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_vec_pretty(&script)?;
        // 原子替换：先写同目录临时文件再 rename，避免崩溃/并发留下半截 JSON。
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)?;
        self.index
            .write()
            .map_err(lock_err)?
            .upsert(script.meta.clone());
        Ok(())
    }

    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        crate::common::helpers::validate_id(id)?;
        let version = match version {
            Some(v) => v,
            None => {
                let v = self.index.read().map_err(lock_err)?.latest_version(id);
                if v == 0 {
                    return Err(Error::NotFound(format!("script {id}")));
                }
                v
            }
        };
        let path = self.script_path(id, version);
        if !path.exists() {
            return Err(Error::NotFound(format!("script {id} v{version}")));
        }
        let data = fs::read(path)?;
        Ok(serde_json::from_slice(&data)?)
    }

    fn latest_version(&self, id: &str) -> Result<u32> {
        let v = self.index.read().map_err(lock_err)?.latest_version(id);
        if v == 0 {
            return Err(Error::NotFound(format!("script {id}")));
        }
        Ok(v)
    }

    fn list_meta(&self) -> Result<Vec<ScriptMeta>> {
        Ok(self.index.read().map_err(lock_err)?.list())
    }

    fn delete_script(&self, id: &str) -> Result<()> {
        crate::common::helpers::validate_id(id)?;
        let dir = self.root.join(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        self.index.write().map_err(lock_err)?.remove(id);
        Ok(())
    }
}

//! 服务组剧本隔离（M4）：多根仓库与候选剧本过滤。

use std::sync::{Arc, RwLock};

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::Result;

use super::{ScriptHealth, ScriptSnapshot, ScriptStore};

/// 把源仓库的全部最新剧本复制到目标仓库（组创建时从全局集初始化）。
pub fn copy_scripts(from: &dyn ScriptStore, to: &dyn ScriptStore) -> Result<()> {
    for meta in from.list_meta()? {
        let script = from.get_script(&meta.id, None)?;
        to.put_script(&script)?;
    }
    Ok(())
}

/// 候选剧本过滤：回放匹配范围 = 候选列表（空列表 = 仓库全部可用）。
pub struct CandidateStore {
    inner: Arc<dyn ScriptStore>,
    candidates: Arc<RwLock<Vec<String>>>,
}

impl CandidateStore {
    pub fn new(inner: Arc<dyn ScriptStore>, candidates: Arc<RwLock<Vec<String>>>) -> Self {
        Self { inner, candidates }
    }

    pub fn inner(&self) -> Arc<dyn ScriptStore> {
        Arc::clone(&self.inner)
    }
}

impl ScriptStore for CandidateStore {
    fn put_script(&self, script: &Script) -> Result<()> {
        self.inner.put_script(script)
    }

    fn put_script_live(&self, script: &Script) -> Result<()> {
        self.inner.put_script_live(script)
    }

    fn merge_script_live(&self, incoming: &Script) -> Result<Script> {
        self.inner.merge_script_live(incoming)
    }

    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.inner.get_script(id, version)
    }

    fn latest_version(&self, id: &str) -> Result<u32> {
        self.inner.latest_version(id)
    }

    fn list_meta(&self) -> Result<Vec<ScriptMeta>> {
        let candidates = self.candidates.read().map_err(|_| {
            crate::common::helpers::error::Error::Internal("candidates lock poisoned".into())
        })?;
        let all = self.inner.list_meta()?;
        if candidates.is_empty() {
            return Ok(all);
        }
        Ok(all
            .into_iter()
            .filter(|m| candidates.iter().any(|c| c == &m.id))
            .collect())
    }

    fn delete_script(&self, id: &str) -> Result<()> {
        self.inner.delete_script(id)
    }

    fn revision(&self) -> u64 {
        self.inner.revision()
    }

    fn bump_revision(&self) {
        self.inner.bump_revision();
    }

    fn get_script_strict(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.inner.get_script_strict(id, version)
    }

    fn get_script_snapshot(&self, id: &str) -> Result<ScriptSnapshot> {
        self.inner.get_script_snapshot(id)
    }

    fn replace_script(
        &self,
        id: &str,
        expected_revision: u64,
        script: &Script,
    ) -> Result<ScriptSnapshot> {
        self.inner.replace_script(id, expected_revision, script)
    }

    fn script_health(&self, id: &str) -> Result<ScriptHealth> {
        self.inner.script_health(id)
    }

    fn health_scan(&self) -> Result<Vec<ScriptHealth>> {
        self.inner.health_scan()
    }
}

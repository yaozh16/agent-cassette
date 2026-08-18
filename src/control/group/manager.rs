use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::common::contracts::script::ScriptMeta;
use crate::common::helpers::error::{Error, Result};
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::{GroupEntry, GroupRouter};
use crate::replay::{create_replay_with_probe, ProbeClient, ReplayConfig};
use crate::script_store::ScriptUpdateSink;
use crate::script_store::{
    copy_scripts, create_store, CandidateStore, ScriptStore, ScriptStoreConfig,
};

use super::config::ServiceGroupConfig;

fn default_modes() -> Vec<String> {
    vec![
        "forward".to_string(),
        "record".to_string(),
        "replay".to_string(),
        "replay-proxy".to_string(),
        "mixed".to_string(),
    ]
}

/// 服务组管理：创建时复制全局剧本集、注册独立策略与回放引擎；
/// 组剧本目录同时登记到共享仓库表，供录制同步写回。
pub struct GroupControl {
    router: Arc<GroupRouter>,
    replay_cfg: ReplayConfig,
    sink: Arc<dyn TelemetrySink>,
    global_store: Arc<dyn ScriptStore>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    candidate_stores: Arc<RwLock<HashMap<String, Arc<CandidateStore>>>>,
    candidates: Arc<RwLock<HashMap<String, Arc<RwLock<Vec<String>>>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    probe_client: Option<Arc<dyn ProbeClient>>,
}

impl GroupControl {
    pub fn new(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    ) -> Self {
        Self::with_probe(
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            sinks,
            None,
        )
    }

    pub fn with_probe(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
        probe_client: Option<Arc<dyn ProbeClient>>,
    ) -> Self {
        Self {
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            candidate_stores: Arc::new(RwLock::new(HashMap::new())),
            candidates: Arc::new(RwLock::new(HashMap::new())),
            sinks,
            probe_client,
        }
    }

    pub fn create(&self, id: Option<String>, cfg: &ServiceGroupConfig) -> Result<Arc<GroupEntry>> {
        let id = id
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("grp-{}", &uuid::Uuid::new_v4().to_string()[..8]));
        crate::common::helpers::validate_id(&id)?;
        if self.router.get(&id).is_some() {
            return Err(Error::Invalid(format!("group {id} already exists")));
        }
        let root = cfg
            .scripts
            .root
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("data/groups/{id}/scripts")));
        let inner = create_store(&ScriptStoreConfig { root })?;
        copy_scripts(self.global_store.as_ref(), inner.as_ref())?;
        let candidates_handle = Arc::new(RwLock::new(cfg.scripts.candidates.clone()));
        let store = Arc::new(CandidateStore::new(inner, Arc::clone(&candidates_handle)));

        let policy = match &cfg.policy {
            Some(p) => p.clone(),
            None => self
                .router
                .default_entry()
                .policy
                .read()
                .map(|p| p.clone())
                .map_err(|_| Error::Internal("policy lock poisoned".into()))?,
        };
        let policy_handle = Arc::new(RwLock::new(policy));
        let replay = create_replay_with_probe(
            &self.replay_cfg,
            store.clone(),
            Arc::clone(&policy_handle),
            self.sink.clone(),
            self.probe_client.clone(),
        )?;
        let sink: Arc<dyn ScriptUpdateSink> = replay.clone();
        self.sinks
            .write()
            .map_err(|_| Error::Internal("sinks lock poisoned".into()))?
            .insert(id.clone(), sink);
        let entry = Arc::new(GroupEntry {
            id: id.clone(),
            policy: policy_handle,
            replay,
            enabled_modes: RwLock::new(if cfg.enabled_modes.is_empty() {
                default_modes()
            } else {
                cfg.enabled_modes.clone()
            }),
            mixed: std::sync::OnceLock::new(),
        });
        self.router.register(Arc::clone(&entry))?;
        self.group_stores
            .write()
            .map_err(|_| Error::Internal("group stores lock poisoned".into()))?
            .insert(id.clone(), store.clone());
        self.candidate_stores
            .write()
            .map_err(|_| Error::Internal("candidate stores lock poisoned".into()))?
            .insert(id.clone(), store);
        self.candidates
            .write()
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))?
            .insert(id, candidates_handle);
        Ok(entry)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.router.unregister(id)?;
        self.group_stores
            .write()
            .map_err(|_| Error::Internal("group stores lock poisoned".into()))?
            .remove(id);
        self.candidate_stores
            .write()
            .map_err(|_| Error::Internal("candidate stores lock poisoned".into()))?
            .remove(id);
        self.candidates
            .write()
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))?
            .remove(id);
        self.sinks
            .write()
            .map_err(|_| Error::Internal("sinks lock poisoned".into()))?
            .remove(id);
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<serde_json::Value>> {
        self.router
            .list()
            .iter()
            .map(|entry| {
                let policy = entry
                    .policy
                    .read()
                    .map(|p| p.clone())
                    .map_err(|_| Error::Internal("policy lock poisoned".into()))?;
                let count = if entry.id == "default" {
                    self.global_store.list_meta()?.len()
                } else {
                    self.group_stores
                        .read()
                        .map_err(|_| Error::Internal("group stores lock poisoned".into()))?
                        .get(&entry.id)
                        .map(|s| s.list_meta().map(|m| m.len()).unwrap_or(0))
                        .unwrap_or(0)
                };
                Ok(serde_json::json!({
                    "id": entry.id,
                    "enabled_modes": entry.modes(),
                    "policy": policy,
                    "script_count": count,
                }))
            })
            .collect()
    }

    pub fn get_policy(&self, id: &str) -> Result<RuntimePolicy> {
        self.router
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .policy
            .read()
            .map(|p| p.clone())
            .map_err(|_| Error::Internal("policy lock poisoned".into()))
    }

    pub fn put_policy(&self, id: &str, policy: RuntimePolicy) -> Result<()> {
        let entry = self
            .router
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?;
        *entry
            .policy
            .write()
            .map_err(|_| Error::Internal("policy lock poisoned".into()))? = policy;
        Ok(())
    }

    pub fn get_candidates(&self, id: &str) -> Result<Vec<String>> {
        self.candidates
            .read()
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))?
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .read()
            .map(|c| c.clone())
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))
    }

    pub fn put_candidates(&self, id: &str, list: Vec<String>) -> Result<()> {
        *self
            .candidates
            .read()
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))?
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .write()
            .map_err(|_| Error::Internal("candidates lock poisoned".into()))? = list;
        if let Some(store) = self
            .group_stores
            .read()
            .map_err(|_| Error::Internal("group stores lock poisoned".into()))?
            .get(id)
        {
            store.bump_revision();
        }
        Ok(())
    }

    pub fn put_modes(&self, id: &str, modes: Vec<String>) -> Result<()> {
        self.router
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .set_modes(modes)
    }

    /// 全局剧本 / session 列表（录制 session URL 即剧本 id）。
    pub fn list_global_scripts(&self) -> Result<Vec<ScriptMeta>> {
        self.global_store.list_meta()
    }

    /// 服务组内剧本列表（组目录全量，不按候选过滤）。
    pub fn list_group_scripts(&self, id: &str) -> Result<Vec<ScriptMeta>> {
        self.candidate_stores
            .read()
            .map_err(|_| Error::Internal("candidate stores lock poisoned".into()))?
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .inner()
            .list_meta()
    }
}

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::common::contracts::script::ScriptMeta;
use crate::common::helpers::error::{Error, Result};
use crate::common::operation_directory::OperationDirectory;
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::{GroupEntry, GroupRouter, LlmBackend, ModeEnable};
use crate::replay::{
    create_replay_with_fallback, create_replay_with_probe_and_fallback_in, ProbeClient,
    ReplayConfig,
};
use crate::script_store::ScriptUpdateSink;
use crate::script_store::{
    copy_scripts, create_store, create_store_in, CandidateStore, ScriptStore, ScriptStoreConfig,
};

use super::config::ServiceGroupConfig;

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
    operation_directory: Option<Arc<OperationDirectory>>,
    fallback_backend: Option<Arc<dyn LlmBackend>>,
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
        Self::with_probe_and_directory(
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            sinks,
            probe_client,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_probe_in(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        operation_directory: Arc<OperationDirectory>,
    ) -> Self {
        Self::with_probe_and_directory(
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            sinks,
            probe_client,
            Some(operation_directory),
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_probe_and_fallback_in(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        operation_directory: Arc<OperationDirectory>,
        fallback_backend: Option<Arc<dyn LlmBackend>>,
    ) -> Self {
        Self::with_probe_and_directory(
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            sinks,
            probe_client,
            Some(operation_directory),
            fallback_backend,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_fallback(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        fallback_backend: Option<Arc<dyn LlmBackend>>,
    ) -> Self {
        Self::with_probe_and_directory(
            router,
            replay_cfg,
            sink,
            global_store,
            group_stores,
            sinks,
            probe_client,
            None,
            fallback_backend,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_probe_and_directory(
        router: Arc<GroupRouter>,
        replay_cfg: ReplayConfig,
        sink: Arc<dyn TelemetrySink>,
        global_store: Arc<dyn ScriptStore>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        operation_directory: Option<Arc<OperationDirectory>>,
        fallback_backend: Option<Arc<dyn LlmBackend>>,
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
            operation_directory,
            fallback_backend,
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
        let fallback = PathBuf::from(format!("data/groups/{id}/scripts"));
        let root = cfg.scripts.root.clone().unwrap_or_else(|| fallback.clone());
        let store_config = ScriptStoreConfig { root };
        let inner = match self.operation_directory.as_deref() {
            Some(directory) => {
                let root = cfg.scripts.resolve_root(fallback, directory);
                create_store_in(&ScriptStoreConfig { root }, directory)?
            }
            None => create_store(&store_config)?,
        };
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
        let replay = match self.operation_directory.as_deref() {
            Some(directory) => create_replay_with_probe_and_fallback_in(
                &self.replay_cfg,
                store.clone(),
                Arc::clone(&policy_handle),
                self.sink.clone(),
                self.probe_client.clone(),
                self.fallback_backend.clone(),
                directory,
            )?,
            None => create_replay_with_fallback(
                &self.replay_cfg,
                store.clone(),
                Arc::clone(&policy_handle),
                self.sink.clone(),
                self.probe_client.clone(),
                self.fallback_backend.clone(),
            )?,
        };
        let sink: Arc<dyn ScriptUpdateSink> = replay.clone();
        self.sinks
            .write()
            .map_err(|_| Error::Internal("sinks lock poisoned".into()))?
            .insert(id.clone(), sink);
        let entry = Arc::new(GroupEntry {
            id: id.clone(),
            policy: policy_handle,
            replay,
            enabled_modes: RwLock::new(cfg.mode_enable.clone()),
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
                    "mode_enable": entry.mode_enable(),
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
        if id == "default" {
            return Ok(Vec::new());
        }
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

    pub fn put_modes(&self, id: &str, modes: ModeEnable) -> Result<()> {
        if id == "default" {
            return self.router.default_entry().set_modes(modes);
        }
        self.router
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .set_modes(modes)
    }

    /// 全局剧本 / session 列表（录制 session URL 即剧本 id）。
    pub fn list_global_scripts(&self) -> Result<Vec<ScriptMeta>> {
        self.global_store.list_meta()
    }

    /// 读取组内实际副本，不受回放候选范围影响。
    pub fn get_group_script(
        &self,
        group: &str,
        id: &str,
    ) -> Result<crate::common::contracts::script::Script> {
        let store = if group == "default" {
            Arc::clone(&self.global_store)
        } else {
            self.candidate_stores
                .read()
                .map_err(|_| Error::Internal("candidate stores lock poisoned".into()))?
                .get(group)
                .ok_or_else(|| Error::NotFound(format!("group {group}")))?
                .inner()
        };
        match store.script_health(id)?.status {
            crate::script_store::ScriptHealthStatus::Missing => {
                Err(Error::NotFound(format!("script {id}")))
            }
            crate::script_store::ScriptHealthStatus::Corrupted => {
                Err(Error::Conflict(format!("script {id} corrupted")))
            }
            crate::script_store::ScriptHealthStatus::Ok => store.get_script_strict(id, None),
        }
    }

    /// 服务组内剧本列表（组目录全量，不按候选过滤）。
    pub fn list_group_scripts(&self, id: &str) -> Result<Vec<ScriptMeta>> {
        if id == "default" {
            return self.global_store.list_meta();
        }
        self.candidate_stores
            .read()
            .map_err(|_| Error::Internal("candidate stores lock poisoned".into()))?
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))?
            .inner()
            .list_meta()
    }
}

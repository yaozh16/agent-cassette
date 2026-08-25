use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use crate::common::contracts::hook::HookOperation;
use crate::common::contracts::protocol::ToolCall;
use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::common::telemetry::sink::TelemetrySink;
use crate::script_store::{ScriptStore, ScriptUpdateSink};

use super::super::builder::ScriptBuilder;
use super::super::config::RecorderConfig;
use super::super::format::ProviderFormatter;
use super::super::telemetry::RecorderTelemetry;
use super::super::trim::ToolTrim;
use super::super::version::VersionManager;
use super::super::SessionRecording;

/// per-session 锁条目上限：超出后逐出一条（仅影响并发录制窗口，无正确性影响）。
const SESSION_LOCKS_CAP: usize = 8192;

#[derive(Debug, Clone)]
pub struct ChunkRecord {
    pub delta: String,
    pub ts_ms: u32,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone)]
pub struct Trajectory {
    pub session_id: String,
    /// 服务组 id（默认组为空字符串）。
    pub group: String,
    pub provider: String,
    pub model: String,
    pub request: NormalizedRequest,
    pub chunks: Vec<ChunkRecord>,
    pub ttft_ms: u32,
    pub tpot_ms: Option<f64>,
    pub output_tokens: Option<u32>,
    pub output_duration_us: Option<u64>,
    pub finish_reason: Option<String>,
    pub hook_operation: Option<HookOperation>,
}

pub struct SessionRecorder {
    builder: ScriptBuilder,
    trimmer: Arc<dyn ToolTrim>,
    formatter: Arc<dyn ProviderFormatter>,
    version: VersionManager,
    store: Arc<dyn ScriptStore>,
    telemetry: RecorderTelemetry,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    /// per-session 互斥：串行化"读旧剧本 -> 合并 -> 写回"，防止并发录制丢节点。
    session_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl SessionRecorder {
    pub fn new(
        cfg: &RecorderConfig,
        store: Arc<dyn ScriptStore>,
        sink: Arc<dyn TelemetrySink>,
        group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
        sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    ) -> Result<Arc<dyn SessionRecording>> {
        Ok(Arc::new(Self {
            builder: ScriptBuilder::new(),
            trimmer: super::super::trim::create_trim(&cfg.trim),
            formatter: super::super::format::create_formatter(&cfg.format),
            version: VersionManager::new(),
            store,
            telemetry: RecorderTelemetry::new(sink),
            group_stores,
            sinks,
            session_locks: Arc::new(Mutex::new(HashMap::new())),
        }))
    }

    async fn record(&self, traj: Trajectory) -> Result<Script> {
        let group = traj.group.clone();
        let mut script = self.builder.build(&traj)?;
        script = self.trimmer.trim(script)?;
        script = self.formatter.format(script)?;
        let id = script.meta.id.clone();
        let session_guard = {
            let mut map = self
                .session_locks
                .lock()
                .map_err(|_| Error::Internal("session locks poisoned".into()))?;
            map.entry(id.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        if let Ok(mut map) = self.session_locks.lock() {
            if map.len() > SESSION_LOCKS_CAP {
                if let Some(key) = map.keys().next().cloned() {
                    map.remove(&key);
                }
            }
        }
        let _guard = session_guard
            .lock()
            .map_err(|_| Error::Internal("session lock poisoned".into()))?;
        let existing = self.store.get_script(&id, None).ok();
        match existing.clone() {
            Some(mut old) => {
                // 就地更新：同键替换节点、新键追加节点，版本保持不变；
                // 回放侧通过 ScriptUpdateSink 实时插入内存索引，无需重建。
                for node in &script.nodes {
                    if let Some(slot) = old.nodes.iter_mut().find(|n| n.match_key == node.match_key)
                    {
                        *slot = node.clone();
                    } else {
                        old.nodes.push(node.clone());
                    }
                }
                script = old;
            }
            None => {
                script.meta.version = self.version.next_version(&id, self.store.as_ref())?;
            }
        }
        self.store.put_script_live(&script)?;
        self.telemetry.emit(
            "script_produced",
            &group,
            &traj.session_id,
            &traj.session_id,
            serde_json::json!({
                "script_id": script.meta.id,
                "version": script.meta.version,
                "nodes": script.nodes.len(),
            }),
        );
        if let Ok(sinks) = self.sinks.read() {
            if let Some(s) = sinks.get("default") {
                s.on_script_updated(existing.map(Arc::new), Arc::new(script.clone()));
            }
        }
        if !group.is_empty() {
            let group_store = self
                .group_stores
                .read()
                .map_err(|_| Error::Internal("group stores lock poisoned".into()))?
                .get(&group)
                .cloned();
            if let Some(store) = group_store {
                let mut synced = script.clone();
                let g_existing = store.get_script(&synced.meta.id, None).ok();
                match g_existing.clone() {
                    Some(mut old) => {
                        for node in &synced.nodes {
                            if let Some(slot) =
                                old.nodes.iter_mut().find(|n| n.match_key == node.match_key)
                            {
                                *slot = node.clone();
                            } else {
                                old.nodes.push(node.clone());
                            }
                        }
                        synced = old;
                    }
                    None => {
                        synced.meta.version =
                            self.version.next_version(&synced.meta.id, store.as_ref())?;
                    }
                }
                store.put_script_live(&synced)?;
                self.telemetry.emit(
                    "group_script_synced",
                    &group,
                    &traj.session_id,
                    &traj.session_id,
                    serde_json::json!({
                        "script_id": synced.meta.id,
                        "version": synced.meta.version,
                        "nodes": synced.nodes.len(),
                    }),
                );
                if let Ok(sinks) = self.sinks.read() {
                    if let Some(s) = sinks.get(&group) {
                        s.on_script_updated(g_existing.map(Arc::new), Arc::new(synced.clone()));
                    }
                }
            }
        }
        Ok(script)
    }
}

#[async_trait::async_trait]
impl SessionRecording for SessionRecorder {
    async fn record_trajectory(&self, traj: Trajectory) -> Result<Script> {
        self.record(traj).await
    }
}

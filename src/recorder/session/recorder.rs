use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use crate::common::contracts::hook::HookOperation;
use crate::common::contracts::protocol::{LlmRequest, ToolCall};
use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::common::telemetry::sink::TelemetrySink;
use crate::script_store::{ScriptStore, ScriptUpdateSink};

use super::super::actrail::{ActrailExporter, ResponseUsage};
use super::super::builder::ScriptBuilder;
use super::super::config::RecorderConfig;
use super::super::format::ProviderFormatter;
use super::super::telemetry::RecorderTelemetry;
use super::super::trim::ToolTrim;
use super::super::SessionRecording;

/// per-session 锁条目上限：超出后逐出一条（仅影响并发录制窗口，无正确性影响）。
const SESSION_LOCKS_CAP: usize = 8192;

#[derive(Debug, Clone)]
pub struct ChunkRecord {
    pub delta: String,
    pub ts_ms: u32,
    pub tool_calls: Vec<ToolCall>,
    pub raw: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Trajectory {
    pub session_id: String,
    /// 服务组 id（默认组为空字符串）。
    pub group: String,
    pub provider: String,
    pub model: String,
    pub request: NormalizedRequest,
    /// 原始 LLM 请求（该轨迹对应的客户端请求），供 actrail-kv 采集。
    pub request_raw: Option<LlmRequest>,
    pub chunks: Vec<ChunkRecord>,
    pub ttft_ms: u32,
    pub tpot_ms: Option<f64>,
    /// 上游返回的 prompt token 数（可用时）。
    pub prompt_tokens: Option<u32>,
    /// 上游返回的 KV 命中 token 数（OpenAI cached_tokens / Anthropic cache_read）。
    pub cached_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub output_duration_us: Option<u64>,
    /// 总耗时（请求发出到上游流结束）；未收到流结束信号时为 `None`。
    pub total_duration_us: Option<u64>,
    /// 请求到达网关的绝对时刻（epoch 微秒）；负载画像用。
    pub started_at_us: Option<u64>,
    pub finish_reason: Option<String>,
    pub hook_operation: Option<HookOperation>,
}

pub struct SessionRecorder {
    builder: ScriptBuilder,
    trimmer: Arc<dyn ToolTrim>,
    formatter: Arc<dyn ProviderFormatter>,
    store: Arc<dyn ScriptStore>,
    telemetry: RecorderTelemetry,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    actrail: ActrailExporter,
    retain_request_raw: bool,
    /// per-session 互斥：稳定同 session 录制顺序；仓库 merge 事务负责防止并发写丢节点。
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
            store,
            telemetry: RecorderTelemetry::new(sink),
            group_stores,
            sinks,
            actrail: ActrailExporter::new(cfg.actrail.clone()),
            retain_request_raw: cfg.session.retain_request_raw,
            session_locks: Arc::new(Mutex::new(HashMap::new())),
        }))
    }

    async fn record(&self, traj: Trajectory) -> Result<Script> {
        let group = traj.group.clone();
        let mut script = self.builder.build(&traj)?;
        if !self.retain_request_raw {
            script.request_raw = None;
        }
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
        script = self.store.merge_script_live(&script)?;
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
                s.on_script_updated(None, Arc::new(script.clone()));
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
                let synced = store.merge_script_live(&script)?;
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
                        s.on_script_updated(None, Arc::new(synced.clone()));
                    }
                }
            }
        }
        let response_usage = traj.prompt_tokens.map(|prompt_tokens| ResponseUsage {
            prompt_tokens,
            cached_tokens: traj.cached_tokens.unwrap_or(0),
            completion_tokens: traj.output_tokens.unwrap_or(0),
            // 没有输出 chunk 就没有首 token 时延可言，保持缺失而不是 0。
            ttft_ms: (!traj.chunks.is_empty()).then(|| u64::from(traj.ttft_ms)),
            total_ms: traj.total_duration_us.map(|duration| duration / 1000),
        });
        self.actrail
            .export(traj.request_raw.as_ref(), &traj.session_id, response_usage);
        Ok(script)
    }
}

#[async_trait::async_trait]
impl SessionRecording for SessionRecorder {
    async fn record_trajectory(&self, traj: Trajectory) -> Result<Script> {
        self.record(traj).await
    }
}

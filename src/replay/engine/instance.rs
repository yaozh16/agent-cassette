//! 回放引擎装配与按更新时间懒加载的索引缓存。
use super::locked::LockedSession;
use crate::common::helpers::error::{Error, Result};
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::LlmBackend;
use crate::replay::config::ReplayConfig;
use crate::replay::hook::{create_replay_hook_gate, create_replay_hook_gate_in, ReplayHookGate};
use crate::replay::matcher::{GlobalIndex, SelectPolicy};
use crate::replay::probe::ProbeClient;
use crate::replay::script::ScriptLoader;
use crate::replay::shaping::model::config::ModelConfig;
use crate::replay::telemetry::ReplayTelemetry;
use crate::script_store::{ScriptStore, ScriptUpdateSink};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, RwLock};
use tokio::sync::Semaphore;

pub struct ReplayEngine {
    pub(super) loader: Arc<ScriptLoader>,
    pub(super) select: SelectPolicy,
    pub(super) global:
        Arc<RwLock<Option<(crate::replay::script::Revision, Arc<RwLock<GlobalIndex>>)>>>,
    pub(super) model_config: ModelConfig,
    pub(super) hook_gate: Arc<dyn ReplayHookGate>,
    pub(super) in_flight: Arc<AtomicUsize>,
    pub(super) policy: Arc<RwLock<RuntimePolicy>>,
    pub(super) telemetry: ReplayTelemetry,
    pub(super) probe_client: Option<Arc<dyn ProbeClient>>,
    pub(super) probe_sem: Arc<Semaphore>,
    pub(super) fallback: Option<Arc<dyn LlmBackend>>,
    /// 锁带回放：per-(tape, instance) 游标状态。
    pub(super) locked_sessions: RwLock<std::collections::HashMap<String, LockedSession>>,
    /// 回放轨迹导出器（bootstrap 装配；未注入时回放不直推 actrail）。
    pub(super) actrail: RwLock<Option<crate::recorder::actrail::ActrailExporter>>,
}

impl ReplayEngine {
    /// 运行策略未覆盖候选选择时实际使用的启动值。
    pub(crate) fn startup_selection(&self) -> SelectPolicy {
        self.select
    }

    /// 容量模型未被运行策略覆盖时，界面与执行共用这份启动参数。
    pub(crate) fn startup_model(&self) -> crate::control::runtime::policy::ModelShapePolicy {
        crate::control::runtime::policy::ModelShapePolicy {
            ttft_ms: self.model_config.base.ttft_ms,
            tpot_ms: self.model_config.base.tpot_ms,
            queue_limit: self.model_config.queue.limit,
            cache_hit_rate: self.model_config.kv.cache_hit_rate,
            tokens_per_ms: self.model_config.prefix.tokens_per_ms,
            pd_separated: self.model_config.pd.separated,
        }
    }

    pub fn new(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
    ) -> Result<Self> {
        Self::with_probe(cfg, store, policy, sink, None)
    }

    pub fn with_probe(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
        probe_client: Option<Arc<dyn ProbeClient>>,
    ) -> Result<Self> {
        Self::with_hook_gate(
            cfg,
            store,
            policy,
            sink,
            probe_client,
            create_replay_hook_gate(&cfg.hook),
            None,
        )
    }

    pub fn with_fallback(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        fallback: Option<Arc<dyn LlmBackend>>,
    ) -> Result<Self> {
        Self::with_hook_gate(
            cfg,
            store,
            policy,
            sink,
            probe_client,
            create_replay_hook_gate(&cfg.hook),
            fallback,
        )
    }

    pub fn with_probe_in(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Result<Self> {
        Self::with_probe_and_fallback_in(cfg, store, policy, sink, probe_client, None, directory)
    }

    pub fn with_probe_and_fallback_in(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        fallback: Option<Arc<dyn LlmBackend>>,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Result<Self> {
        Self::with_hook_gate(
            cfg,
            store,
            policy,
            sink,
            probe_client,
            create_replay_hook_gate_in(&cfg.hook, directory),
            fallback,
        )
    }

    fn with_hook_gate(
        cfg: &ReplayConfig,
        store: Arc<dyn ScriptStore>,
        policy: Arc<RwLock<RuntimePolicy>>,
        sink: Arc<dyn TelemetrySink>,
        probe_client: Option<Arc<dyn ProbeClient>>,
        hook_gate: Arc<dyn ReplayHookGate>,
        fallback: Option<Arc<dyn LlmBackend>>,
    ) -> Result<Self> {
        Ok(Self {
            loader: Arc::new(ScriptLoader::new(store)),
            select: cfg.matcher.select,
            global: Arc::new(RwLock::new(None)),
            model_config: cfg.shaping.model.clone(),
            hook_gate,
            in_flight: Arc::new(AtomicUsize::new(0)),
            policy,
            telemetry: ReplayTelemetry::new(sink),
            probe_client,
            probe_sem: Arc::new(Semaphore::new(cfg.probe.max_concurrency)),
            fallback,
            locked_sessions: RwLock::new(std::collections::HashMap::new()),
            actrail: RwLock::new(None),
        })
    }

    pub(super) fn ensure_global(&self) -> Result<Arc<RwLock<GlobalIndex>>> {
        // 索引由访问方按需构建，通知仅更新时间，不参与索引锁和读取。
        let mut cache = self
            .global
            .write()
            .map_err(|_| Error::Internal("global index lock poisoned".into()))?;
        let revision = self.loader.revision();
        if let Some((cached, index)) = cache.as_ref() {
            if *cached == revision {
                return Ok(Arc::clone(index));
            }
        }
        let mut scripts = Vec::new();
        for id in self.loader.list_ids()? {
            scripts.push((id.clone(), self.loader.load_latest(&id)?));
        }
        let index = Arc::new(RwLock::new(GlobalIndex::build(&scripts)));
        // 构建期间的新通知保留为较新的时间，下一次访问继续刷新。
        *cache = Some((revision, Arc::clone(&index)));
        Ok(index)
    }
}

impl ScriptUpdateSink for ReplayEngine {
    fn on_script_updated(&self) {
        self.loader.mark_dirty();
    }
}

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};
use std::time::Duration;

use async_trait::async_trait;
use futures::Stream;
use tokio::sync::Semaphore;

use crate::common::contracts::protocol::{
    ChunkChoice, Delta, LlmChunk, SseEvent, ToolCallDelta, ToolFunctionDelta,
};
use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::{BackendContext, BackendStream, LlmBackend};
use crate::replay::probe::{
    build_sync_stream, spawn_probe_measurement, ProbeClient, ProbeMode, ProbeOnError, ProbePlan,
};
use crate::script_store::{ScriptStore, ScriptUpdateSink};

use super::config::ReplayConfig;
use super::fault::{create_fault, FaultInjector};
use super::hook::{create_replay_hook_gate, create_replay_hook_gate_in, ReplayHookGate};
use super::matcher::{GlobalIndex, SelectPolicy};
use super::rng::SeededRng;
use super::script::ScriptLoader;
use super::shaping::{create_shaper, ChunkTiming, LatencyShaper, ResponsePlan, ShapeContext};
use super::telemetry::ReplayTelemetry;

pub struct ReplayEngine {
    loader: Arc<ScriptLoader>,
    select: SelectPolicy,
    global: Arc<RwLock<Option<(u64, Arc<RwLock<GlobalIndex>>)>>>,
    model_shaper: Arc<dyn LatencyShaper>,
    hook_gate: Arc<dyn ReplayHookGate>,
    in_flight: Arc<AtomicUsize>,
    policy: Arc<RwLock<RuntimePolicy>>,
    telemetry: ReplayTelemetry,
    probe_client: Option<Arc<dyn ProbeClient>>,
    probe_sem: Arc<Semaphore>,
    fallback: Option<Arc<dyn LlmBackend>>,
    /// 锁带回放：per-(tape, instance) 游标状态。
    locked_sessions: RwLock<std::collections::HashMap<String, LockedSession>>,
}

/// 锁带会话的游标状态。
struct LockedSession {
    cursor: usize,
    last_access_us: u64,
}

/// 锁带匹配结果。
struct LockedMatch {
    script: Arc<Script>,
    node_idx: usize,
    /// cursor / retry / resync / miss（遥测用）。
    tier: &'static str,
    cursor_before: usize,
    cursor_after: usize,
}

impl ReplayEngine {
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
            model_shaper: create_shaper(&cfg.shaping),
            hook_gate,
            in_flight: Arc::new(AtomicUsize::new(0)),
            policy,
            telemetry: ReplayTelemetry::new(sink),
            probe_client,
            probe_sem: Arc::new(Semaphore::new(cfg.probe.max_concurrency)),
            fallback,
            locked_sessions: RwLock::new(std::collections::HashMap::new()),
        })
    }

    fn ensure_global(&self) -> Result<Arc<RwLock<GlobalIndex>>> {
        let rev = self.loader.revision()?;
        {
            let cache = self
                .global
                .read()
                .map_err(|_| Error::Internal("global index lock poisoned".into()))?;
            if let Some((cached, idx)) = cache.as_ref() {
                if *cached == rev {
                    return Ok(Arc::clone(idx));
                }
            }
        }
        let ids = self.loader.list_ids()?;
        let mut scripts = Vec::new();
        for id in &ids {
            scripts.push((id.clone(), self.loader.load_latest(id)?));
        }
        let idx = Arc::new(RwLock::new(GlobalIndex::build(&scripts)));
        let mut cache = self
            .global
            .write()
            .map_err(|_| Error::Internal("global index lock poisoned".into()))?;
        *cache = Some((rev, Arc::clone(&idx)));
        Ok(idx)
    }
}

/// 录制追加节点后就地插入内存索引（不触发指纹重建 / 全局失效）。
impl ScriptUpdateSink for ReplayEngine {
    fn on_script_updated(&self, _previous: Option<Arc<Script>>, script: Arc<Script>) {
        if let Ok(mut global) = self.global.write() {
            if let Some((_, idx)) = global.as_mut() {
                if let Ok(mut idx) = idx.write() {
                    idx.upsert_nodes(&script);
                }
            }
        }
        self.loader.update_cache(script);
    }
}

impl ReplayEngine {
    fn locked_match(
        &self,
        lock: &crate::gateway::router::ReplayLock,
        normalized: &NormalizedRequest,
        now_us: u64,
    ) -> Result<LockedMatch> {
        let script = self.loader.load_latest(&lock.tape_id)?;
        let key = format!("{}/{}", lock.tape_id, lock.instance_id);
        let cursor_before;
        let cursor_after;
        let node_idx;

        {
            let mut sessions = self
                .locked_sessions
                .write()
                .map_err(|_| Error::Internal("locked sessions poisoned".into()))?;
            if sessions.len() > 10_000 {
                sessions.retain(|_, s| now_us.saturating_sub(s.last_access_us) < 600_000_000);
            }
            let session = sessions.entry(key).or_insert(LockedSession {
                cursor: 0,
                last_access_us: now_us,
            });
            session.last_access_us = now_us;
            cursor_before = session.cursor;

            let c = session.cursor;
            if c < script.nodes.len() && node_prefix_match(&script.nodes[c], normalized) {
                node_idx = c;
                session.cursor = c + 1;
                cursor_after = c + 1;
                return Ok(LockedMatch {
                    script,
                    node_idx,
                    tier: "cursor",
                    cursor_before,
                    cursor_after,
                });
            }
            if c > 0 && node_prefix_match(&script.nodes[c - 1], normalized) {
                node_idx = c - 1;
                cursor_after = c;
                return Ok(LockedMatch {
                    script,
                    node_idx,
                    tier: "retry",
                    cursor_before,
                    cursor_after,
                });
            }
            match find_node_in_tape(&script, normalized) {
                Some(idx) => {
                    node_idx = idx;
                    session.cursor = idx + 1;
                    cursor_after = idx + 1;
                }
                None => {
                    return Ok(LockedMatch {
                        script,
                        node_idx: usize::MAX,
                        tier: "miss",
                        cursor_before,
                        cursor_after: c,
                    });
                }
            }
        }

        Ok(LockedMatch {
            script,
            node_idx,
            tier: "resync",
            cursor_before,
            cursor_after,
        })
    }
}

fn node_prefix_match(
    node: &crate::common::contracts::script::ScriptNode,
    normalized: &NormalizedRequest,
) -> bool {
    use crate::common::contracts::script::MatchKey;
    match &node.match_key {
        MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
        MatchKey::Exact(e) => &normalized.content_sig == e,
        MatchKey::Structured(s) => {
            s.model.as_deref() == Some(normalized.model.as_str()) || s.model.is_none()
        }
    }
}

fn find_node_in_tape(script: &Script, normalized: &NormalizedRequest) -> Option<usize> {
    use crate::common::contracts::script::MatchKey;
    let mut best: Option<(usize, usize)> = None;
    for (i, node) in script.nodes.iter().enumerate() {
        let matched = match &node.match_key {
            MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
            MatchKey::Exact(e) => &normalized.content_sig == e,
            MatchKey::Structured(_) => false,
        };
        if matched {
            let len = match &node.match_key {
                MatchKey::Prefix(p) => p.len(),
                MatchKey::Exact(e) => e.len(),
                _ => 0,
            };
            match best {
                Some((best_len, _)) if best_len >= len => {}
                _ => best = Some((len, i)),
            }
        }
    }
    best.map(|(_, i)| i)
}

#[async_trait]
impl LlmBackend for ReplayEngine {
    async fn stream(
        &self,
        ctx: BackendContext,
        req: crate::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        let normalized = NormalizedRequest::from(&req);
        let policy = self
            .policy
            .read()
            .map(|p| p.clone())
            .map_err(|_| Error::Internal("policy lock poisoned".into()))?;

        // 锁带路径：三级匹配（cursor / retry / resync），不进全局索引。
        if let Some(lock) = ctx.replay_lock.clone() {
            let lock_ref = &lock;
            let now_us = ctx.received_us;
            let matched = self.locked_match(lock_ref, &normalized, now_us)?;
            if matched.tier == "miss" {
                self.telemetry.emit(
                    "replay.match",
                    &ctx.group,
                    &ctx.session_id,
                    &ctx.request_id,
                    serde_json::json!({
                        "mode": "locked",
                        "tier": "miss",
                        "script": lock_ref.tape_id,
                        "cursor": matched.cursor_before,
                    }),
                );
                return super::fallback::decide(
                    self.fallback.clone(),
                    policy.fallback.on_miss,
                    "locked_miss",
                    Some(&lock_ref.tape_id),
                    None,
                    ctx,
                    req,
                    raw,
                    &self.telemetry,
                )
                .await;
            }
            self.telemetry.emit(
                "replay.match",
                &ctx.group,
                &ctx.session_id,
                &ctx.request_id,
                serde_json::json!({
                    "mode": "locked",
                    "tier": matched.tier,
                    "script": matched.script.meta.id,
                    "node": matched.node_idx,
                    "cursor_before": matched.cursor_before,
                    "cursor_after": matched.cursor_after,
                }),
            );
            return self
                .serve_matched_node(
                    matched.script,
                    matched.node_idx,
                    ctx,
                    req,
                    raw,
                    normalized,
                    policy,
                    1,
                    "locked".to_string(),
                )
                .await;
        }

        // 全局内容寻址路径（原有行为，不修改）。
        let global = self.ensure_global()?;
        let candidates = {
            let idx = global
                .read()
                .map_err(|_| Error::Internal("global index lock poisoned".into()))?;
            idx.candidates(&normalized)
        };
        if candidates.is_empty() {
            return super::fallback::decide(
                self.fallback.clone(),
                policy.fallback.on_miss,
                "no_match",
                None,
                None,
                ctx,
                req,
                raw,
                &self.telemetry,
            )
            .await;
        }
        let select_policy = policy.matcher_select.unwrap_or(self.select);
        let candidate_count = candidates.len();
        let select_name = select_policy.as_str().to_string();
        let select_seed = seed_for(policy.seed, &normalized.content_sig);
        let selected = super::matcher::select::select(select_policy, &candidates, select_seed);
        let script_id = selected.script_id.clone();
        let node_idx = selected.node_idx;
        let script = match self.loader.load_latest(&script_id) {
            Ok(script) => script,
            Err(error) => {
                return super::fallback::decide(
                    self.fallback.clone(),
                    policy.fallback.on_miss,
                    "load_error",
                    Some(&script_id),
                    Some(error),
                    ctx,
                    req,
                    raw,
                    &self.telemetry,
                )
                .await;
            }
        };
        self.serve_matched_node(
            script,
            node_idx,
            ctx,
            req,
            raw,
            normalized,
            policy,
            candidate_count,
            select_name,
        )
        .await
    }
}

impl ReplayEngine {
    /// 已匹配节点的公共服务路径：hook → 整形 → 故障注入 → 流构建。
    async fn serve_matched_node(
        &self,
        script: Arc<Script>,
        node_idx: usize,
        ctx: BackendContext,
        req: crate::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
        normalized: NormalizedRequest,
        policy: RuntimePolicy,
        candidate_count: usize,
        select_name: String,
    ) -> Result<BackendStream> {
        let node = &script.nodes[node_idx];
        self.hook_gate.execute(node.hook.as_ref()).await?;

        if let Some(code) = &policy.fault.error_code {
            let msg = serde_json::json!({
                "error": { "message": "injected fault", "type": code }
            })
            .to_string();
            let events =
                futures::stream::iter(vec![Ok(SseEvent::data(msg)), Ok(SseEvent::data("[DONE]"))]);
            return Ok(BackendStream {
                events: Box::pin(events),
            });
        }

        // 运行时策略驱动整形与扰动（M3 动态调参入口）
        let shape_cfg = super::shaping::config::ShapingConfig {
            mode: policy.shaping.mode.clone(),
            direct: super::shaping::config::DirectConfig {
                ttft_ms: policy.shaping.direct.ttft_ms,
                tpot_ms: policy.shaping.direct.tpot_ms,
            },
            model: match &policy.model {
                Some(mp) => model_config_from_policy(mp),
                None => cfg_model_from_policy(),
            },
        };
        let shaper: Arc<dyn LatencyShaper> = if policy.shaping.mode == "model" {
            if policy.model.is_some() {
                create_shaper(&shape_cfg)
            } else {
                Arc::clone(&self.model_shaper)
            }
        } else {
            create_shaper(&shape_cfg)
        };
        let fault_cfg = super::fault::config::FaultConfig {
            enabled: policy.fault.enabled,
            heavy_tail_ms: policy.fault.heavy_tail_ms,
            heavy_tail_prob: policy.fault.heavy_tail_prob,
            mid_stream_after: policy.fault.mid_stream_after,
            reset_after: policy.fault.reset_after,
            error_code: policy.fault.error_code.clone(),
        };
        let fault = create_fault(&fault_cfg);

        let in_flight = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        let ctx_shape = ShapeContext {
            concurrency: in_flight,
            prefix_len: normalized.content_sig.len(),
            ttft_override: ctx.shape.ttft_ms,
            tpot_override: ctx.shape.tpot_ms,
        };
        let plan = shaper.plan(node, &ctx_shape);
        let probe_on = ctx.force_probe || policy.probe.enabled;
        let plan = if probe_on {
            match plan {
                ResponsePlan::Timed(tail) => ResponsePlan::Probe(ProbePlan {
                    spec: policy.probe.clone(),
                    tail,
                }),
                other => other,
            }
        } else {
            plan
        };

        let events: crate::gateway::router::BoxStream<Result<SseEvent>> = match plan {
            ResponsePlan::Timed(mut timings) => {
                let mut rng = SeededRng::new(seed_for(policy.seed, &ctx.request_id));
                let reset_after = fault.inject(&mut timings, &mut rng);
                self.telemetry.emit(
                    "replay.match",
                    &ctx.group,
                    &ctx.session_id,
                    &ctx.request_id,
                    serde_json::json!({ "script": script.meta.id, "node": node_idx, "reset_after": reset_after, "candidates": candidate_count, "select": select_name }),
                );
                Box::pin(build_replay_stream(
                    script,
                    node_idx,
                    timings,
                    reset_after,
                    &ctx.session_id,
                    &req.model,
                    &ctx.request_id,
                    &ctx.group,
                    self.telemetry.clone(),
                ))
            }
            ResponsePlan::Probe(p) => {
                self.telemetry.emit(
                    "replay.match",
                    &ctx.group,
                    &ctx.session_id,
                    &ctx.request_id,
                    serde_json::json!({ "script": script.meta.id, "node": node_idx, "probe": p.spec.mode.as_str(), "candidates": candidate_count, "select": select_name }),
                );
                self.build_probe_stream(script, node_idx, p, &ctx, &req, raw, policy.seed, fault)
                    .await?
                    .events
            }
        };
        Ok(BackendStream {
            events: Box::pin(CountedStream {
                inner: events,
                counter: Arc::clone(&self.in_flight),
            }),
        })
    }
}

impl ReplayEngine {
    /// 探针执行：裁剪请求 → 回调转发（t1）→ 测量打点 → async 静态流 / sync 门控流。
    async fn build_probe_stream(
        &self,
        script: Arc<Script>,
        node_idx: usize,
        plan: ProbePlan,
        ctx: &BackendContext,
        req: &crate::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
        seed: u64,
        fault: Arc<dyn FaultInjector>,
    ) -> Result<BackendStream> {
        let client = self.probe_client.clone().ok_or_else(|| {
            Error::Internal("probe enabled but no probe client configured".into())
        })?;
        let permit = self
            .probe_sem
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::Internal("probe semaphore closed".into()))?;
        let spec = plan.spec.clone();
        let body = trim_body(&raw, &spec);
        let handle = match client
            .probe(&ctx.session_id, &ctx.request_id, &ctx.group, body, &spec)
            .await
        {
            Ok(h) => h,
            Err(e) => {
                return match spec.on_error {
                    ProbeOnError::Fail => Err(e),
                    ProbeOnError::FallbackDirect => {
                        self.telemetry.emit(
                            "replay.probe_fallback",
                            &ctx.group,
                            &ctx.session_id,
                            &ctx.request_id,
                            serde_json::json!({ "error": e.to_string() }),
                        );
                        let mut tail = plan.tail;
                        let mut rng = SeededRng::new(seed_for(seed, &ctx.request_id));
                        let reset_after = fault.inject(&mut tail, &mut rng);
                        let events = build_replay_stream(
                            script,
                            node_idx,
                            tail,
                            reset_after,
                            &ctx.session_id,
                            &req.model,
                            &ctx.request_id,
                            &ctx.group,
                            self.telemetry.clone(),
                        );
                        Ok(BackendStream {
                            events: Box::pin(events),
                        })
                    }
                };
            }
        };
        spawn_probe_measurement(
            handle.clone(),
            &spec,
            ctx.received_us,
            ctx.session_id.clone(),
            ctx.request_id.clone(),
            ctx.group.clone(),
            self.telemetry.clone(),
            permit,
        );
        match spec.mode {
            ProbeMode::Async => {
                // 响应不门控：按原整形节奏输出（tail 即完整时序），探针仅测量。
                let mut tail = plan.tail;
                let mut rng = SeededRng::new(seed_for(seed, &ctx.request_id));
                let reset_after = fault.inject(&mut tail, &mut rng);
                let events = build_replay_stream(
                    script,
                    node_idx,
                    tail,
                    reset_after,
                    &ctx.session_id,
                    &req.model,
                    &ctx.request_id,
                    &ctx.group,
                    self.telemetry.clone(),
                );
                Ok(BackendStream {
                    events: Box::pin(events),
                })
            }
            ProbeMode::Sync => {
                // sync 门控：chunk_0 等真实首包，尾段等真实流尾后按 sync_tail 输出。
                let events = build_sync_stream(
                    script,
                    node_idx,
                    &spec,
                    plan.tail,
                    handle,
                    ctx.session_id.clone(),
                    ctx.request_id.clone(),
                    req.model.clone(),
                    ctx.group.clone(),
                    self.telemetry.clone(),
                );
                Ok(BackendStream {
                    events: Box::pin(events),
                })
            }
        }
    }
}

/// 流计数包装：连接结束（含客户端断开）时递减在飞请求计数，用于负载感知整形。
pub struct CountedStream<S> {
    inner: S,
    counter: Arc<AtomicUsize>,
}

impl<S: futures::Stream + Unpin> futures::Stream for CountedStream<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.inner).poll_next(cx)
    }
}

impl<S> Drop for CountedStream<S> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

fn cfg_model_from_policy() -> super::shaping::model::config::ModelConfig {
    super::shaping::model::config::ModelConfig {
        base: super::shaping::config::DirectConfig {
            ttft_ms: 50,
            tpot_ms: 20,
        },
        queue: super::shaping::model::config::QueueConfig { limit: 100 },
        kv: super::shaping::model::config::KvConfig {
            cache_hit_rate: 0.5,
        },
        prefix: super::shaping::model::config::PrefixConfig {
            tokens_per_ms: 100.0,
        },
        pd: super::shaping::model::config::PdConfig { separated: false },
    }
}

fn model_config_from_policy(
    mp: &crate::control::runtime::policy::ModelShapePolicy,
) -> super::shaping::model::config::ModelConfig {
    super::shaping::model::config::ModelConfig {
        base: super::shaping::config::DirectConfig {
            ttft_ms: mp.ttft_ms,
            tpot_ms: mp.tpot_ms,
        },
        queue: super::shaping::model::config::QueueConfig {
            limit: mp.queue_limit,
        },
        kv: super::shaping::model::config::KvConfig {
            cache_hit_rate: mp.cache_hit_rate,
        },
        prefix: super::shaping::model::config::PrefixConfig {
            tokens_per_ms: mp.tokens_per_ms,
        },
        pd: super::shaping::model::config::PdConfig {
            separated: mp.pd_separated,
        },
    }
}

fn seed_for(seed: u64, request_id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    request_id.hash(&mut hasher);
    hasher.finish()
}

/// 探针请求裁剪：max_tokens 上限 + 可选剥离 tools/tool_choice。
fn trim_body(
    raw: &serde_json::Value,
    spec: &crate::replay::probe::ProbeConfig,
) -> serde_json::Value {
    let mut body = raw.clone();
    body["max_tokens"] = serde_json::json!(spec.max_tokens);
    if spec.strip_tools {
        if let Some(obj) = body.as_object_mut() {
            obj.remove("tools");
            obj.remove("tool_choice");
        }
    }
    body
}

/// 从剧本节点构造单个 SSE chunk 事件（静态流与探针门控流共用）。
pub(crate) fn script_chunk_event(
    script: &Script,
    node_idx: usize,
    chunk_index: usize,
    request_id: &str,
    model: &str,
) -> SseEvent {
    let node = &script.nodes[node_idx];
    let recorded = node.response.chunks.get(chunk_index);
    let delta_content = recorded.and_then(|c| {
        if c.delta.is_empty() {
            None
        } else {
            Some(c.delta.clone())
        }
    });
    let tool_calls: Vec<ToolCallDelta> = recorded
        .map(|c| {
            c.tool_calls
                .iter()
                .enumerate()
                .map(|(i, tc)| ToolCallDelta {
                    index: i,
                    // 还原真实流式结构：仅首片段带 id/name，续片段（id/name 为空）输出 null，
                    // 否则 xiaoo 客户端会把续片段当成新工具调用，无法累积 arguments。
                    id: (!tc.id.is_empty()).then(|| tc.id.clone()),
                    function: Some(ToolFunctionDelta {
                        name: (!tc.function.name.is_empty()).then(|| tc.function.name.clone()),
                        arguments: Some(tc.function.arguments.clone()),
                    }),
                })
                .collect()
        })
        .unwrap_or_default();
    let chunk = LlmChunk {
        id: request_id.to_string(),
        object: "chat.completion.chunk".to_string(),
        created: now_secs(),
        model: model.to_string(),
        choices: vec![ChunkChoice {
            index: 0,
            delta: Delta {
                content: delta_content,
                reasoning_content: None,
                role: None,
                tool_calls,
            },
            finish_reason: None,
        }],
        usage: None,
    };
    SseEvent::data(serde_json::to_string(&chunk).unwrap_or_default())
}

fn build_replay_stream(
    script: Arc<Script>,
    node_idx: usize,
    timings: Vec<ChunkTiming>,
    reset_after: Option<usize>,
    session_id: &str,
    model: &str,
    request_id: &str,
    group: &str,
    telemetry: ReplayTelemetry,
) -> impl Stream<Item = Result<SseEvent>> + Send {
    let session_id = session_id.to_string();
    let request_id = request_id.to_string();
    let model = model.to_string();
    let group = group.to_string();
    let finished = false;

    futures::stream::unfold(
        (
            timings.into_iter(),
            reset_after,
            finished,
            telemetry,
            session_id,
            request_id,
            model,
            group,
            script,
            node_idx,
        ),
        |(
            mut timings,
            reset_after,
            mut finished,
            telemetry,
            session_id,
            request_id,
            model,
            group,
            script,
            node_idx,
        )| async move {
            if finished {
                return None;
            }
            match timings.next() {
                Some(timing) => {
                    if timing.delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(timing.delay_ms)).await;
                    }
                    if let Some(after) = reset_after {
                        if timing.index >= after {
                            finished = true;
                            telemetry.emit(
                                "replay.reset",
                                &group,
                                &session_id,
                                &request_id,
                                serde_json::json!({ "after": after }),
                            );
                            return Some((
                                Ok(SseEvent::data("connection reset").with_event("error")),
                                (
                                    timings,
                                    reset_after,
                                    finished,
                                    telemetry,
                                    session_id,
                                    request_id,
                                    model,
                                    group,
                                    script,
                                    node_idx,
                                ),
                            ));
                        }
                    }
                    telemetry.emit(
                        "replay.chunk",
                        &group,
                        &session_id,
                        &request_id,
                        serde_json::json!({ "chunk_index": timing.index, "delay_ms": timing.delay_ms }),
                    );
                    let ev =
                        script_chunk_event(&script, node_idx, timing.index, &request_id, &model);
                    Some((
                        Ok(ev),
                        (
                            timings,
                            reset_after,
                            finished,
                            telemetry,
                            session_id,
                            request_id,
                            model,
                            group,
                            script,
                            node_idx,
                        ),
                    ))
                }
                None => {
                    finished = true;
                    Some((
                        Ok(SseEvent::data("[DONE]")),
                        (
                            timings,
                            reset_after,
                            finished,
                            telemetry,
                            session_id,
                            request_id,
                            model,
                            group,
                            script,
                            node_idx,
                        ),
                    ))
                }
            }
        },
    )
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

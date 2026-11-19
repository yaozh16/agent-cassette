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
    /// 回放轨迹导出器（bootstrap 装配；未注入时回放不直推 actrail）。
    actrail: RwLock<Option<crate::recorder::actrail::ActrailExporter>>,
}

/// 一条对话链的位置提示：parent 和每个 subagent 各一条。
struct ChainPosition {
    /// 该链最近命中的节点（前缀归属判定用）。
    last_matched: usize,
    /// 该链下一次尝试的节点位置。
    next: usize,
}

/// 锁带会话：per-chain 位置提示集合。
/// 顺序回放 = 1 条；异步 subagent = 每条对话链各一条，互不跳。
struct LockedSession {
    positions: Vec<ChainPosition>,
    last_access_us: u64,
}

/// 锁带匹配结果。
struct LockedMatch {
    script: Arc<Script>,
    node_idx: usize,
    /// cursor / sequential / retry / resync / miss（遥测用）。
    tier: &'static str,
    /// 命中的链（首节点索引，遥测用）。
    chain_root: usize,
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
            actrail: RwLock::new(None),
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
    /// 释放一个锁带回放会话（编排方在发起新 run 前调用，使 instance 名可复用）。
    /// 返回是否存在被释放的会话。幂等：不存在时返回 false。
    ///
    /// 只能显式释放：自动释放（TTL/完成即清）会拆掉耗尽防护（Plan A）——
    /// 该防护依赖已走完的会话持续存在，才能把卡死客户端的循环请求判 miss。
    /// 注入回放轨迹导出器（bootstrap 装配；未注入时回放不直推 actrail）。
    pub fn set_actrail(&self, exporter: crate::recorder::actrail::ActrailExporter) {
        if let Ok(mut slot) = self.actrail.write() {
            *slot = Some(exporter);
        }
    }

    pub fn release_session(&self, tape_id: &str, instance_id: &str) -> bool {
        // IP 掺盐的会话键为 "tape/instance#<ip>"，释放须前缀清扫：
        // 裸键与全部掺盐键一起移除，避免网关重启前同实例名永远无法重置。
        let bare = format!("{}/{}", tape_id, instance_id);
        let salted_prefix = format!("{}/{}#", tape_id, instance_id);
        self.locked_sessions
            .write()
            .map(|mut sessions| {
                let mut released = sessions.remove(&bare).is_some();
                let salted: Vec<String> = sessions
                    .keys()
                    .filter(|k| k.starts_with(&salted_prefix))
                    .cloned()
                    .collect();
                released |= !salted.is_empty();
                for k in salted {
                    sessions.remove(&k);
                }
                released
            })
            .unwrap_or(false)
    }

    fn locked_match(
        &self,
        lock: &crate::gateway::router::ReplayLock,
        normalized: &NormalizedRequest,
        now_us: u64,
        client_ip: Option<std::net::IpAddr>,
    ) -> Result<LockedMatch> {
        let script = self.loader.load_latest(&lock.tape_id)?;
        // 游标键掺客户端 IP：并发容器（IP 天然唯一）共用同一实例名时各自获得
        // 独立游标，同一 IP 顺序回放仍复用游标（保留原有语义）。IP 缺失
        // （单元测试/本地直连）退回纯实例键，行为与改动前一致。
        let key = match client_ip {
            Some(ip) => format!("{}/{}#{}", lock.tape_id, lock.instance_id, ip),
            None => format!("{}/{}", lock.tape_id, lock.instance_id),
        };

        let mut sessions = self
            .locked_sessions
            .write()
            .map_err(|_| Error::Internal("locked sessions poisoned".into()))?;
        if sessions.len() > 10_000 {
            sessions.retain(|_, s| now_us.saturating_sub(s.last_access_us) < 600_000_000);
        }
        let session = sessions.entry(key).or_insert(LockedSession {
            positions: vec![ChainPosition {
                last_matched: 0,
                next: 0,
            }],
            last_access_us: now_us,
        });
        session.last_access_us = now_us;

        // Phase 1: try each chain's position (O(chain) per chain, 通常 1-3 条).
        // 链归属（严格）：请求 content_sig 必须以该链 last_matched 的 key 为前缀，
        // 防止 A 链的游标误吞 B 链的请求（磁带内交错时节点索引不区分链）。
        // 链内顺序：归属检查通过后信任游标位置，即使精确内容匹配失败也返回
        // 游标指向的节点。链归属（前缀检查）是门卫，游标驱动序列顺序；
        // 内容漂移（tool 输出含时间戳等易变内容）不会破坏序列推进。
        for pos in session.positions.iter_mut() {
            if !request_belongs_to_chain(&script, pos.last_matched, normalized) {
                continue;
            }
            // sequential 仅对前缀键链有意义：Exact/Structured 键的归属判定
            // 非前缀语义（恒真），未命中应走 Phase 2 内容寻址而不是顺序吞进。
            let allow_sequential = node_is_prefix_keyed(&script.nodes[pos.last_matched]);
            if let Some(m) = locked_step_in_chain(&script, pos, normalized, allow_sequential) {
                return Ok(m);
            }
        }
        // Phase 1b: 链归属（漂移容忍）：内容漂移后，请求不再以 last_matched 的
        // key 为前缀（key 内嵌录制期易变内容，如 ls -la 的时间戳），但链根
        // key（基础提示词）稳定不变，仍可用根前缀判定归属。仅当严格归属无链
        // 认领时启用：非漂移的他链请求已在 Phase 1 被正确链认领，不会误吞。
        // 根归属通过后直接信任游标位置（tier=sequential），无需再试内容匹配：
        // 链结构保证 node[next].key 以 last_matched.key 为前缀，而请求连
        // last_matched.key 前缀都不满足（严格归属已失败）→ 游标/retry 检查
        // 在此数学上不可能命中，直接推进即可，不 fallback 内容搜索死循环。
        for pos in session.positions.iter_mut() {
            if request_belongs_to_chain(&script, pos.last_matched, normalized) {
                continue; // 严格归属可判定的链已在 Phase 1 处理。
            }
            let root = chain_root_of(&script, pos.last_matched);
            if root == pos.last_matched || !request_belongs_to_chain(&script, root, normalized) {
                continue;
            }
            if pos.next < script.nodes.len() {
                let node_idx = pos.next;
                pos.last_matched = node_idx;
                pos.next = next_in_chain(&script, node_idx);
                return Ok(LockedMatch {
                    script: script.clone(),
                    node_idx,
                    tier: "sequential",
                    chain_root: chain_root_of(&script, node_idx),
                    cursor_before: node_idx,
                    cursor_after: pos.next,
                });
            }
        }

        // Phase 2: resync（带内内容寻址）。
        let Some(node_idx) = find_node_in_tape(&script, normalized) else {
            return Ok(LockedMatch {
                script: script.clone(),
                node_idx: usize::MAX,
                tier: "miss",
                chain_root: usize::MAX,
                cursor_before: 0,
                cursor_after: 0,
            });
        };

        // Phase 3: chain 归属（resync 结果是已有链的延续还是新链）。
        // 耗尽防护（Plan A）：磁带走完后客户端继续请求时，阻止已走完链
        // 的重归/从已走完根重建，返回 miss 让客户端收到终止信号后自行停止。
        // 两种循环形态都由这里封死：
        //   卡末节点（4992）：Phase 2 命中末节点 → 归属到已耗尽链 → 被阻止
        //   从头重走（4045）：Phase 2 命中链根 → 从已走完根建新链 → 被阻止
        // 子代理链未走完时其 position 的 next < len，不受影响。
        let miss_on_exhaustion = || {
            Ok(LockedMatch {
                script: script.clone(),
                node_idx: usize::MAX,
                tier: "miss",
                chain_root: usize::MAX,
                cursor_before: 0,
                cursor_after: 0,
            })
        };
        let mut assigned = false;
        for pos in session.positions.iter_mut() {
            if node_continues_chain(&script, node_idx, pos.last_matched) {
                if pos.next >= script.nodes.len() && node_idx <= pos.last_matched {
                    return miss_on_exhaustion();
                }
                pos.last_matched = node_idx;
                pos.next = next_in_chain(&script, node_idx);
                assigned = true;
                break;
            }
        }
        if !assigned {
            let root_already_walked = session.positions.iter().any(|p| {
                chain_root_of(&script, p.last_matched) == node_idx && p.next >= script.nodes.len()
            });
            if root_already_walked {
                return miss_on_exhaustion();
            }
            session.positions.push(ChainPosition {
                last_matched: node_idx,
                next: next_in_chain(&script, node_idx),
            });
            if session.positions.len() > 16 {
                session.positions.remove(0);
            }
        }

        Ok(LockedMatch {
            script: script.clone(),
            node_idx,
            tier: "resync",
            chain_root: chain_root_of(&script, node_idx),
            cursor_before: node_idx,
            cursor_after: node_idx + 1,
        })
    }
}

/// 链内步进：cursor（精确前缀命中）→ retry（同请求幂等）→ sequential
/// （信任游标）。链归属检查由调用方完成；None 表示该链游标已走完。
fn locked_step_in_chain(
    script: &Arc<Script>,
    pos: &mut ChainPosition,
    normalized: &NormalizedRequest,
    allow_sequential: bool,
) -> Option<LockedMatch> {
    if pos.next < script.nodes.len() {
        let node_idx = pos.next;
        if node_prefix_match(&script.nodes[pos.next], normalized) {
            pos.last_matched = node_idx;
            pos.next = next_in_chain(script, node_idx);
            return Some(LockedMatch {
                script: script.clone(),
                node_idx,
                tier: "cursor",
                chain_root: chain_root_of(script, node_idx),
                cursor_before: node_idx,
                cursor_after: pos.next,
            });
        }
    }
    // Retry（必须在 sequential 之前检查）：精确匹配 last_matched
    // （同请求重发返回同一节点，幂等）。前缀匹配会误吞下一轮，只查精确。
    if pos.last_matched < script.nodes.len() {
        if let Some(key) = node_key(&script.nodes[pos.last_matched]) {
            if normalized.content_sig == key {
                return Some(LockedMatch {
                    script: script.clone(),
                    node_idx: pos.last_matched,
                    tier: "retry",
                    chain_root: chain_root_of(script, pos.last_matched),
                    cursor_before: pos.next,
                    cursor_after: pos.next,
                });
            }
        }
    }
    // 链内顺序：归属已通过，游标有效 → 信任游标位置返回该节点，
    // 不 fallback 到内容搜索（避免内容漂移时死循环回 node[0]）。
    if allow_sequential && pos.next < script.nodes.len() {
        let node_idx = pos.next;
        pos.last_matched = node_idx;
        pos.next = next_in_chain(script, node_idx);
        return Some(LockedMatch {
            script: script.clone(),
            node_idx,
            tier: "sequential",
            chain_root: chain_root_of(script, node_idx),
            cursor_before: node_idx,
            cursor_after: pos.next,
        });
    }
    None
}

/// 节点是否持前缀键（sequential 漂移容忍仅对前缀链有意义）。
fn node_is_prefix_keyed(node: &crate::common::contracts::script::ScriptNode) -> bool {
    use crate::common::contracts::script::MatchKey;
    matches!(&node.match_key, MatchKey::Prefix(_))
}

/// 节点 Q 是否延续 last_matched 所在的链（Q 的 key 以 last_matched 的 key 为前缀）。
fn node_continues_chain(script: &Script, node_idx: usize, last_matched: usize) -> bool {
    use crate::common::contracts::script::MatchKey;
    match (
        &script.nodes[node_idx].match_key,
        &script.nodes[last_matched].match_key,
    ) {
        (MatchKey::Prefix(q), MatchKey::Prefix(l)) => q.starts_with(l.as_str()),
        (MatchKey::Exact(q), MatchKey::Exact(l)) => q.starts_with(l.as_str()),
        _ => false,
    }
}

/// 请求是否属于 last_matched 所在的链（请求 content_sig 以该节点 key 为前缀）。
fn request_belongs_to_chain(
    script: &Script,
    last_matched: usize,
    normalized: &NormalizedRequest,
) -> bool {
    use crate::common::contracts::script::MatchKey;
    match &script.nodes[last_matched].match_key {
        MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
        _ => true,
    }
}

/// 节点的 key 值（Prefix / Exact 的字符串）。
fn node_key(node: &crate::common::contracts::script::ScriptNode) -> Option<&str> {
    use crate::common::contracts::script::MatchKey;
    match &node.match_key {
        MatchKey::Prefix(p) => Some(p.as_str()),
        MatchKey::Exact(e) => Some(e.as_str()),
        _ => None,
    }
}

/// 当前节点所在链的下一个节点（跳过磁带内其他链的交错节点）。
fn next_in_chain(script: &Script, current: usize) -> usize {
    let Some(current_key) = node_key(&script.nodes[current]) else {
        return current + 1;
    };
    for i in (current + 1)..script.nodes.len() {
        if let Some(key) = node_key(&script.nodes[i]) {
            if key.starts_with(current_key) {
                return i;
            }
        }
    }
    script.nodes.len()
}

/// 节点所在链的根（沿前缀祖先回溯到最短前缀节点）。
fn chain_root_of(script: &Script, node_idx: usize) -> usize {
    use crate::common::contracts::script::MatchKey;
    let key = match &script.nodes[node_idx].match_key {
        MatchKey::Prefix(p) => p.clone(),
        _ => return node_idx,
    };
    let mut best_root = node_idx;
    let mut best_len = key.len();
    for (i, node) in script.nodes.iter().enumerate() {
        if i == node_idx {
            continue;
        }
        if let MatchKey::Prefix(p) = &node.match_key {
            if p.len() < best_len && key.starts_with(p.as_str()) {
                best_root = i;
                best_len = p.len();
            }
        }
    }
    best_root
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

        // 锁带路径：四级匹配（cursor / retry / sequential / resync），不进全局索引。
        if let Some(lock) = ctx.replay_lock.clone() {
            let lock_ref = &lock;
            let now_us = ctx.received_us;
            let matched = self.locked_match(lock_ref, &normalized, now_us, ctx.client_ip)?;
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
                    "chain_root": matched.chain_root,
                    "cursor_key": match ctx.client_ip {
                        Some(ip) => format!("{}/{}#{}", lock_ref.tape_id, lock_ref.instance_id, ip),
                        None => format!("{}/{}", lock_ref.tape_id, lock_ref.instance_id),
                    },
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
/// 优先使用录制的原始帧（协议保真：finish_reason/role/usage 等字段不丢失），
/// 老磁带无 raw 字段时回退到重构路径，并在末帧补 finish_reason。
pub(crate) fn script_chunk_event(
    script: &Script,
    node_idx: usize,
    chunk_index: usize,
    request_id: &str,
    model: &str,
) -> SseEvent {
    let node = &script.nodes[node_idx];
    let recorded = node.response.chunks.get(chunk_index);

    if let Some(rec) = recorded {
        if let Some(raw) = &rec.raw {
            if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(raw) {
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("id".into(), serde_json::json!(request_id));
                    obj.insert("model".into(), serde_json::json!(model));
                }
                return SseEvent::data(value.to_string());
            }
        }
    }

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
                    id: (!tc.id.is_empty()).then(|| tc.id.clone()),
                    function: Some(ToolFunctionDelta {
                        name: (!tc.function.name.is_empty()).then(|| tc.function.name.clone()),
                        arguments: Some(tc.function.arguments.clone()),
                    }),
                })
                .collect()
        })
        .unwrap_or_default();

    let is_last = chunk_index + 1 >= node.response.chunks.len();
    let finish_reason = if is_last {
        node.response.finish_reason.clone()
    } else {
        None
    };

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
            finish_reason,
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
            // 绝对时间锚定：流开始时刻 + 累计计划偏移 = 每帧目标时刻。
            tokio::time::Instant::now(),
            0u64,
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
            anchor,
            mut cum_delay_ms,
        )| async move {
            if finished {
                return None;
            }
            match timings.next() {
                Some(timing) => {
                    // 绝对时间锚定：目标时刻 = 流起点 + 累计计划偏移。宿主机忙导致
                    // 唤醒迟到时立即发送追帧，超睡不跨帧累积（旧实现逐帧相对
                    // sleep，9831 帧 × 30ms 超睡 ≈ +300s 系统性漂移）。
                    cum_delay_ms += timing.delay_ms;
                    let deadline = anchor + Duration::from_millis(cum_delay_ms);
                    if deadline > tokio::time::Instant::now() {
                        tokio::time::sleep_until(deadline).await;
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
                                    anchor,
                                    cum_delay_ms,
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
                            anchor,
                            cum_delay_ms,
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
                            anchor,
                            cum_delay_ms,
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

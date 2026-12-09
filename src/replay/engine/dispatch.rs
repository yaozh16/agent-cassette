//! 将匹配结果交给 Hook、整形、故障注入和探针执行。
use super::instance::ReplayEngine;
use super::stream::{
    build_replay_stream, cfg_model_from_policy, model_config_from_policy, seed_for, trim_body,
    CountedStream,
};
use crate::common::contracts::protocol::SseEvent;
use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::{BackendContext, BackendStream, LlmBackend};
use crate::replay::fault::{create_fault, FaultInjector};
use crate::replay::probe::{
    build_sync_stream, spawn_probe_measurement, ProbeMode, ProbeOnError, ProbePlan,
};
use crate::replay::rng::SeededRng;
use crate::replay::shaping::{create_shaper, LatencyShaper, ResponsePlan, ShapeContext};
use async_trait::async_trait;
use std::sync::atomic::Ordering;
use std::sync::Arc;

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
                return crate::replay::fallback::decide(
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
            return crate::replay::fallback::decide(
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
        let selected =
            crate::replay::matcher::select::select(select_policy, &candidates, select_seed);
        let script_id = selected.script_id.clone();
        let node_idx = selected.node_idx;
        let script = match self.loader.load_latest(&script_id) {
            Ok(script) => script,
            Err(error) => {
                return crate::replay::fallback::decide(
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
        let shape_cfg = crate::replay::shaping::config::ShapingConfig {
            mode: policy.shaping.mode.clone(),
            direct: crate::replay::shaping::config::DirectConfig {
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
        let fault_cfg = crate::replay::fault::config::FaultConfig {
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

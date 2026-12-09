//! 从剧本构造响应帧与响应流，并维护在飞请求计数。
use crate::common::contracts::protocol::{
    ChunkChoice, Delta, LlmChunk, SseEvent, ToolCallDelta, ToolFunctionDelta,
};
use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;
use crate::replay::shaping::ChunkTiming;
use crate::replay::telemetry::ReplayTelemetry;
use futures::Stream;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

/// 流计数包装：连接结束（含客户端断开）时递减在飞请求计数，用于负载感知整形。
pub struct CountedStream<S> {
    pub(super) inner: S,
    pub(super) counter: Arc<AtomicUsize>,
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

pub(super) fn cfg_model_from_policy() -> crate::replay::shaping::model::config::ModelConfig {
    crate::replay::shaping::model::config::ModelConfig {
        base: crate::replay::shaping::config::DirectConfig {
            ttft_ms: 50,
            tpot_ms: 20,
        },
        queue: crate::replay::shaping::model::config::QueueConfig { limit: 100 },
        kv: crate::replay::shaping::model::config::KvConfig {
            cache_hit_rate: 0.5,
        },
        prefix: crate::replay::shaping::model::config::PrefixConfig {
            tokens_per_ms: 100.0,
        },
        pd: crate::replay::shaping::model::config::PdConfig { separated: false },
    }
}

pub(super) fn model_config_from_policy(
    mp: &crate::control::runtime::policy::ModelShapePolicy,
) -> crate::replay::shaping::model::config::ModelConfig {
    crate::replay::shaping::model::config::ModelConfig {
        base: crate::replay::shaping::config::DirectConfig {
            ttft_ms: mp.ttft_ms,
            tpot_ms: mp.tpot_ms,
        },
        queue: crate::replay::shaping::model::config::QueueConfig {
            limit: mp.queue_limit,
        },
        kv: crate::replay::shaping::model::config::KvConfig {
            cache_hit_rate: mp.cache_hit_rate,
        },
        prefix: crate::replay::shaping::model::config::PrefixConfig {
            tokens_per_ms: mp.tokens_per_ms,
        },
        pd: crate::replay::shaping::model::config::PdConfig {
            separated: mp.pd_separated,
        },
    }
}

pub(super) fn seed_for(seed: u64, request_id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    request_id.hash(&mut hasher);
    hasher.finish()
}

/// 探针请求裁剪：max_tokens 上限 + 可选剥离 tools/tool_choice。
pub(super) fn trim_body(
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

pub(super) fn build_replay_stream(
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

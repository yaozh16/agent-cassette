//! 探针同步门控：sync 模式按真实首包/流尾逐步输出剧本。

use std::sync::Arc;
use std::time::Duration;

use futures::Stream;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

use crate::common::contracts::protocol::SseEvent;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::replay::engine::script_chunk_event;
use crate::replay::shaping::ChunkTiming;
use crate::replay::telemetry::ReplayTelemetry;

use super::client::ProbeHandle;
use super::config::{ProbeConfig, ProbeOnError, SyncTailMode};

/// 同步门控状态机。
struct SyncState {
    phase: SyncPhase,
    script: Arc<Script>,
    node_idx: usize,
    next_chunk: usize,
    chunk_count: usize,
    tail: Vec<ChunkTiming>,
    tail_mode: SyncTailMode,
    first_rx: watch::Receiver<Option<u64>>,
    end_rx: watch::Receiver<Option<u64>>,
    timeout_ms: u64,
    on_error: ProbeOnError,
    fallback: bool,
    session_id: String,
    request_id: String,
    model: String,
    group: String,
    telemetry: ReplayTelemetry,
}

enum SyncPhase {
    AwaitFirst,
    AwaitEnd,
    Tail,
    Done,
}

/// sync 门控流：chunk_0 等真实首包，尾段等真实流尾后按 sync_tail 输出。
pub fn build_sync_stream(
    script: Arc<Script>,
    node_idx: usize,
    spec: &ProbeConfig,
    tail: Vec<ChunkTiming>,
    handle: ProbeHandle,
    session_id: String,
    request_id: String,
    model: String,
    group: String,
    telemetry: ReplayTelemetry,
) -> impl Stream<Item = Result<SseEvent>> + Send {
    let chunk_count = script.nodes[node_idx].response.chunks.len();
    futures::stream::unfold(
        SyncState {
            phase: SyncPhase::AwaitFirst,
            script,
            node_idx,
            next_chunk: 0,
            chunk_count,
            tail,
            tail_mode: spec.sync_tail,
            first_rx: handle.first_byte,
            end_rx: handle.stream_end,
            timeout_ms: spec.timeout_ms,
            on_error: spec.on_error,
            fallback: false,
            session_id,
            request_id,
            model,
            group,
            telemetry,
        },
        |mut st| async move {
            match st.phase {
                SyncPhase::Done => None,
                SyncPhase::AwaitFirst => {
                    if !st.fallback
                        && timeout(Duration::from_millis(st.timeout_ms), st.first_rx.changed())
                            .await
                            .is_err()
                    {
                        if st.on_error == ProbeOnError::Fail {
                            return Some((
                                Err(Error::Internal("probe first-byte timeout".into())),
                                st,
                            ));
                        }
                        st.fallback = true;
                    }
                    let ev =
                        script_chunk_event(&st.script, st.node_idx, 0, &st.request_id, &st.model);
                    st.next_chunk = 1;
                    st.telemetry.emit(
                        "replay.chunk",
                        &st.group,
                        &st.session_id,
                        &st.request_id,
                        serde_json::json!({ "chunk_index": 0 }),
                    );
                    st.phase = SyncPhase::AwaitEnd;
                    Some((Ok(ev), st))
                }
                SyncPhase::AwaitEnd => {
                    if !st.fallback
                        && timeout(Duration::from_millis(st.timeout_ms), st.end_rx.changed())
                            .await
                            .is_err()
                    {
                        if st.on_error == ProbeOnError::Fail {
                            return Some((
                                Err(Error::Internal("probe stream-end timeout".into())),
                                st,
                            ));
                        }
                        st.fallback = true;
                    }
                    st.phase = SyncPhase::Tail;
                    step_tail(st).await
                }
                SyncPhase::Tail => step_tail(st).await,
            }
        },
    )
}

async fn step_tail(mut st: SyncState) -> Option<(Result<SseEvent>, SyncState)> {
    if st.next_chunk >= st.chunk_count {
        st.phase = SyncPhase::Done;
        return Some((Ok(SseEvent::data("[DONE]")), st));
    }
    let idx = st.next_chunk;
    let delay = match st.tail_mode {
        SyncTailMode::Burst => 0,
        SyncTailMode::Paced => st.tail.get(idx).map(|t| t.delay_ms).unwrap_or(0),
        SyncTailMode::Recorded => {
            let node = &st.script.nodes[st.node_idx];
            let prev = node
                .response
                .chunks
                .get(idx.wrapping_sub(1))
                .map(|c| c.ts_ms)
                .unwrap_or(0);
            node.response
                .chunks
                .get(idx)
                .map(|c| (c.ts_ms as u64).saturating_sub(prev as u64))
                .unwrap_or(0)
        }
    };
    if delay > 0 {
        sleep(Duration::from_millis(delay)).await;
    }
    let ev = script_chunk_event(&st.script, st.node_idx, idx, &st.request_id, &st.model);
    st.next_chunk += 1;
    st.telemetry.emit(
        "replay.chunk",
        &st.group,
        &st.session_id,
        &st.request_id,
        serde_json::json!({ "chunk_index": idx }),
    );
    Some((Ok(ev), st))
}

/// 探针测量打点：async / sync 共用，聚合 t0/t1/t2/t2_end。
pub fn spawn_probe_measurement(
    handle: ProbeHandle,
    spec: &ProbeConfig,
    received_us: u64,
    session_id: String,
    request_id: String,
    group: String,
    telemetry: ReplayTelemetry,
    _permit: tokio::sync::OwnedSemaphorePermit,
) {
    let mut first_rx = handle.first_byte.clone();
    let mut end_rx = handle.stream_end.clone();
    let mode = spec.mode;
    let sync_tail = spec.sync_tail;
    let timeout_ms = spec.timeout_ms;
    tokio::spawn(async move {
        let t2 = wait_signal(&mut first_rx, timeout_ms).await;
        let t2_end = wait_signal(&mut end_rx, timeout_ms).await;
        telemetry.emit(
            "replay.probe",
            &group,
            &session_id,
            &request_id,
            serde_json::json!({
                "mode": mode.as_str(),
                "sync_tail": sync_tail.as_str(),
                "t0_us": received_us,
                "t1_us": handle.sent_us,
                "t2_us": t2,
                "t2_end_us": t2_end,
            }),
        );
    });
}

async fn wait_signal(rx: &mut watch::Receiver<Option<u64>>, timeout_ms: u64) -> Option<u64> {
    if timeout(Duration::from_millis(timeout_ms), rx.changed())
        .await
        .is_ok()
    {
        *rx.borrow()
    } else {
        None
    }
}

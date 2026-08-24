use std::sync::{Arc, RwLock};

use futures::StreamExt;
use tokio::sync::mpsc;

use crate::common::contracts::protocol::{LlmChunk, SseEvent, ToolCall, ToolFunction};
use crate::common::helpers::error::Result;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::control::runtime::policy::RuntimePolicy;
use crate::recorder::{RecordingHook, SessionRecording};

use super::super::account::AccountManager;
use super::super::governance::{Governance, GovernanceRequest};
use super::super::provider::{BoxStream, ProviderRegistry};
use super::super::telemetry::ProxyTelemetry;
use super::super::trajectory::TrajectoryObserver;
use super::config::ForwardConfig;

pub struct ForwardStream {
    pub events: BoxStream<Result<SseEvent>>,
}

pub struct ForwardRouter {
    pub(crate) registry: Arc<ProviderRegistry>,
    pub(crate) account: Arc<dyn AccountManager>,
    governance: Arc<dyn Governance>,
    policy: Arc<RwLock<RuntimePolicy>>,
    recorder: Option<Arc<dyn SessionRecording>>,
    recording_hook: Option<Arc<dyn RecordingHook>>,
    telemetry: ProxyTelemetry,
    clock: SystemClock,
}

impl ForwardRouter {
    pub fn governance(&self) -> Arc<dyn Governance> {
        Arc::clone(&self.governance)
    }
}

impl ForwardRouter {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        _cfg: &ForwardConfig,
        registry: Arc<ProviderRegistry>,
        account: Arc<dyn AccountManager>,
        governance: Arc<dyn Governance>,
        recorder: Option<Arc<dyn SessionRecording>>,
        recording_hook: Option<Arc<dyn RecordingHook>>,
        policy: Arc<RwLock<RuntimePolicy>>,
        telemetry: ProxyTelemetry,
    ) -> Result<Self> {
        Ok(Self {
            registry,
            account,
            governance,
            policy,
            recorder,
            recording_hook,
            telemetry,
            clock: SystemClock,
        })
    }

    pub async fn forward(
        &self,
        session_id: &str,
        request_id: &str,
        group: &str,
        force_recording: bool,
        body: serde_json::Value,
    ) -> Result<ForwardStream> {
        let session_id = session_id.to_string();
        let request_id = request_id.to_string();
        let group = group.to_string();
        let recording = self
            .policy
            .read()
            .map(|policy| policy.proxy.recording)
            .unwrap_or(false)
            || force_recording;
        let hook_operation = if recording {
            match self.recording_hook.as_ref() {
                Some(hook) => hook.before_request(&session_id).await?,
                None => None,
            }
        } else {
            None
        };
        let account = self.account.select()?;
        self.governance.check(&GovernanceRequest {
            session_id: &session_id,
            request_id: &request_id,
            account: &account.provider,
        })?;
        let adapter = self.registry.select(&account.provider)?;

        let mut body_for_provider = body.clone();
        body_for_provider["model"] = serde_json::Value::String(account.model.clone());

        let started_ms = self.clock.now_us() / 1000;
        let mut observer = TrajectoryObserver::new(
            &session_id,
            &account.provider,
            &account.model,
            &body,
            started_ms,
        );
        let provider_stream = adapter.stream_chat(body_for_provider).await?;

        // 有界通道：慢消费者时向 Provider 流施加背压，避免无界内存增长。
        let (tx, rx) = mpsc::channel(1024);
        let recorder = if recording {
            self.recorder.clone()
        } else {
            None
        };
        let telemetry = self.telemetry.clone();
        let governance = Arc::clone(&self.governance);
        let clock = self.clock;
        tokio::spawn(async move {
            let mut stream = provider_stream.events;
            let mut total_chars = 0usize;
            while let Some(ev) = stream.next().await {
                let now_ms = clock.now_us() / 1000;
                match ev {
                    Ok(sse) => {
                        if let Some(chunk) = parse_chunk(&sse) {
                            total_chars += chunk.delta.chars().count();
                            observer.record(chunk, now_ms);
                        }
                        if tx.send(Ok(sse)).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e)).await;
                        break;
                    }
                }
            }
            governance.bill(
                &GovernanceRequest {
                    session_id: &session_id,
                    request_id: &request_id,
                    account: "",
                },
                (total_chars / 4) as u64,
            );
            if let Some(rec) = recorder {
                let mut traj = observer.finish();
                traj.group = group.clone();
                traj.hook_operation = hook_operation;
                match rec.record_trajectory(traj).await {
                    Ok(script) => {
                        telemetry.emit(
                            "trajectory_recorded",
                            &group,
                            &session_id,
                            &request_id,
                            serde_json::json!({ "script_id": script.meta.id, "version": script.meta.version }),
                        );
                    }
                    Err(e) => tracing::warn!("record trajectory failed: {e}"),
                }
            }
        });

        let events =
            futures::stream::unfold(
                rx,
                |mut rx| async move { rx.recv().await.map(|ev| (ev, rx)) },
            );
        Ok(ForwardStream {
            events: Box::pin(events),
        })
    }
}

fn parse_chunk(sse: &SseEvent) -> Option<crate::recorder::session::ChunkRecord> {
    let chunk: LlmChunk = serde_json::from_str(&sse.data).ok()?;
    let choice = chunk.choices.first()?;
    let delta = choice.delta.content.clone().unwrap_or_default();
    // 真实流中工具调用按片段到达：首片段带 id/name，后续片段仅带 arguments（id/name 为 null）。
    // 此处对缺省 id/name 回退为空串并保留片段，否则 filter_map 会把参数片段整条丢弃，
    // 录制的剧本只剩 {"name":"bash","arguments":""}，回放时 xiaoo 拿到空参数工具调用。
    let tool_calls = choice
        .delta
        .tool_calls
        .iter()
        .filter_map(|td| {
            let function = td.function.as_ref()?;
            Some(ToolCall {
                id: td.id.clone().unwrap_or_default(),
                function: ToolFunction {
                    name: function.name.clone().unwrap_or_default(),
                    arguments: function.arguments.clone().unwrap_or_default(),
                },
            })
        })
        .collect();
    Some(crate::recorder::session::ChunkRecord {
        delta,
        ts_ms: 0,
        tool_calls,
    })
}

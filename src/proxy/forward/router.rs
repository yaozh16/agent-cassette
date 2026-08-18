use std::sync::{Arc, RwLock};

use futures::StreamExt;
use tokio::sync::mpsc;

use crate::common::contracts::protocol::{LlmChunk, SseEvent, ToolCall, ToolFunction};
use crate::common::helpers::error::Result;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::control::runtime::policy::RuntimePolicy;
use crate::recorder::SessionRecording;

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
        policy: Arc<RwLock<RuntimePolicy>>,
        telemetry: ProxyTelemetry,
    ) -> Result<Self> {
        Ok(Self {
            registry,
            account,
            governance,
            policy,
            recorder,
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
        let recording = self
            .policy
            .read()
            .map(|p| p.proxy.recording)
            .unwrap_or(false)
            || force_recording;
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
    let tool_calls = choice
        .delta
        .tool_calls
        .iter()
        .filter_map(|td| {
            let id = td.id.clone()?;
            let function = td.function.as_ref()?;
            Some(ToolCall {
                id,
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

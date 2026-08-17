use std::sync::{Arc, RwLock};

use async_trait::async_trait;

use agent_cassette::common::helpers::error::Result;
use agent_cassette::common::telemetry::sink::TelemetrySink;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::runtime::policy::{
    DirectShapePolicy, FaultPolicy, ProxyPolicy, RuntimePolicy, ShapingPolicy,
};
use agent_cassette::control::{
    create_account_control, create_runtime_control, create_script_control,
};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::mixed::MixedBackend;
use agent_cassette::gateway::router::{BackendContext, BackendStream, LlmBackend};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::{Gateway, GatewayConfig, ModeRouter};
use agent_cassette::proxy::{create_proxy, Proxy, ProxyConfig};
use agent_cassette::recorder::{create_recorder, RecorderConfig, SessionRecording};
use agent_cassette::replay::{create_replay, ReplayConfig};
use agent_cassette::script_store::{create_store, ScriptStoreConfig};
use agent_cassette::telemetry::{start_telemetry, TelemetryConfig};

#[derive(Debug, serde::Deserialize)]
struct AppConfig {
    gateway: GatewayConfig,
    proxy: ProxyConfig,
    recorder: RecorderConfig,
    replay: ReplayConfig,
    script_store: ScriptStoreConfig,
    control: agent_cassette::control::ControlConfig,
    telemetry: TelemetryConfig,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "config.toml".to_string());
    let raw = std::fs::read_to_string(&config_path)?;
    let cfg: AppConfig = toml::from_str(&raw)?;

    // 打点导出器：所有容器共享同一传输
    let telemetry = start_telemetry(&cfg.telemetry)?;
    let sink: Arc<dyn TelemetrySink> = telemetry.sink();

    // 剧本仓库
    let store = create_store(&cfg.script_store)?;

    // 录制（proxy 录制模式的消费端）
    let recorder: Arc<dyn SessionRecording> =
        create_recorder(&cfg.recorder, store.clone(), sink.clone())?;

    // 运行策略（控制面与数据面共享）
    let policy_handle = Arc::new(RwLock::new(RuntimePolicy {
        mode: cfg.gateway.router.default_mode,
        seed: cfg.replay.seed,
        shaping: ShapingPolicy {
            mode: cfg.replay.shaping.mode.clone(),
            direct: DirectShapePolicy {
                ttft_ms: cfg.replay.shaping.direct.ttft_ms,
                tpot_ms: cfg.replay.shaping.direct.tpot_ms,
            },
        },
        fault: FaultPolicy {
            enabled: cfg.replay.fault.enabled,
            heavy_tail_ms: cfg.replay.fault.heavy_tail_ms,
            heavy_tail_prob: cfg.replay.fault.heavy_tail_prob,
            mid_stream_after: cfg.replay.fault.mid_stream_after,
            reset_after: cfg.replay.fault.reset_after,
            error_code: cfg.replay.fault.error_code.clone(),
        },
        proxy: ProxyPolicy {
            recording: cfg.proxy.forward.recording,
        },
    }));

    // 真实转发
    let proxy = create_proxy(
        &cfg.proxy,
        Some(recorder),
        policy_handle.clone(),
        sink.clone(),
    )?;

    // 回放引擎
    let replay = create_replay(
        &cfg.replay,
        store.clone(),
        policy_handle.clone(),
        sink.clone(),
    )?;

    // 模式路由：转发后端包装 proxy，混合后端叠加整形，回放后端为 ReplayEngine
    let forward_backend: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let mixed_backend: Arc<dyn LlmBackend> = Arc::new(MixedBackend::new(
        forward_backend.clone(),
        policy_handle.clone(),
    ));
    let replay_backend: Arc<dyn LlmBackend> = replay;
    let router = Arc::new(ModeRouter::new(
        forward_backend,
        mixed_backend,
        replay_backend,
        policy_handle.clone(),
    ));

    // 管理面
    let _runtime_control = create_runtime_control(&cfg.control.runtime, policy_handle.clone());
    let _script_control = create_script_control(&cfg.control.script, store.clone());
    let _account_control = create_account_control(&cfg.control.account, create_vault());

    // 接入网关
    let auth = create_auth(&cfg.gateway.auth);
    let edge_telemetry = Arc::new(EdgeTelemetry::new(sink));
    let gateway = Arc::new(Gateway::new(&cfg.gateway, router, auth, edge_telemetry));

    gateway.serve().await
}

struct ForwardBackend {
    proxy: Arc<Proxy>,
}

#[async_trait]
impl LlmBackend for ForwardBackend {
    async fn stream(
        &self,
        ctx: BackendContext,
        _req: agent_cassette::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        let stream = self
            .proxy
            .router()
            .forward(&ctx.session_id, &ctx.request_id, raw)
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}

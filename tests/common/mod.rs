//! 容器级真实端到端回归测试（真实进程 / 真实端口，禁止任何 Mock）。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::protocol::LlmRequest;
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
use agent_cassette::common::operation_directory::{
    create_operation_directory, OperationDirectoryConfig,
};
use agent_cassette::control::account::config::AccountControlConfig;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::create_account_control;
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control_with_updates, ScriptControlConfig};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{
    BackendContext, BackendStream, GroupEntry, GroupRouter, LlmBackend,
};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::{Gateway, GatewayConfig};
use agent_cassette::proxy::{create_proxy, Proxy, ProxyConfig};
use agent_cassette::recorder::{create_recorder, RecorderConfig};
use agent_cassette::replay::{create_replay, ReplayConfig};
use agent_cassette::script_store::{
    create_store, ScriptStore, ScriptStoreConfig, ScriptUpdateSink,
};
use agent_cassette::telemetry::{start_telemetry, TelemetryConfig};
use agent_cassette::upstream::{
    create_upstream_service, CredentialInput, UpstreamInput, UpstreamKind, UpstreamService,
};
use async_trait::async_trait;
use futures::StreamExt;

#[derive(serde::Deserialize)]
pub struct TestConfig {
    pub gateway: GatewayConfig,
    pub proxy: ProxyConfig,
    pub recorder: RecorderConfig,
    pub replay: ReplayConfig,
    pub script_store: ScriptStoreConfig,
    pub telemetry: TelemetryConfig,
}

pub fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("agent-cassette-e2e-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

pub fn base_toml(
    port: u16,
    script_root: &str,
    telemetry_path: &str,
    shaping_mode: &str,
    state_file: &str,
) -> String {
    format!(
        r#"
[gateway.transport]
listen_addr = "127.0.0.1:{port}"
[gateway.protocol]
[gateway.router]
default_mode = "replay"
[gateway.auth]
enabled = false
[gateway.control]
[gateway.telemetry]

[proxy.forward]
recording = false
[proxy.governance]
[proxy.account]
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://127.0.0.1:9/v1"
api_key_env = "DASHSCOPE_API_KEY"
[proxy.trajectory]
[proxy.telemetry]

[recorder.session]
[recorder.builder]
[recorder.trim]
[recorder.format]
provider = "openai"
[recorder.version]
[recorder.telemetry]

[replay]
seed = 42
[replay.shaping]
mode = "{shaping_mode}"
[replay.shaping.direct]
ttft_ms = 5
tpot_ms = 5
[replay.shaping.model.base]
ttft_ms = 5
tpot_ms = 5
[replay.shaping.model.queue]
limit = 100
[replay.shaping.model.kv]
cache_hit_rate = 0.5
[replay.shaping.model.prefix]
tokens_per_ms = 100.0
[replay.shaping.model.pd]
separated = false
[replay.fault]
enabled = false

[script_store]
root = "{script_root}"
[control.runtime]
[control.script]
[control.account]
[control.state]
state_file = "{state_file}"
[telemetry]
export_path = "{telemetry_path}"
buffer_capacity = 64
"#
    )
}

pub fn parse_config(raw: &str) -> TestConfig {
    toml::from_str(raw).expect("parse test config")
}

pub fn sample_script() -> Script {
    Script {
        meta: ScriptMeta {
            id: "s1".to_string(),
            name: "sample".to_string(),
            version: 1,
            created_at_us: 0,
            node_count: 1,
            source_session: None,
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![ScriptNode {
            match_key: MatchKey::Prefix("hello".to_string()),
            response: RecordedResponseData {
                started_at_us: None,
                total_duration_us: None,
                chunks: vec![
                    RecordedChunk {
                        raw: None,
                        delta: "你".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                    RecordedChunk {
                        raw: None,
                        delta: "好".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                ],
                ttft_ms: 5,
                tpot_ms: Some(5.0),
                prompt_tokens: None,
                cached_tokens: None,
                output_tokens: Some(2),
                output_duration_us: Some(5_000),
                finish_reason: Some("stop".to_string()),
            },
            hook: None,
            weight: 1.0,
        }],
        request_raw: None,
    }
}

pub fn chunk_contents(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(data) = line.strip_prefix("data: ") {
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(c) = v["choices"][0]["delta"]["content"].as_str() {
                    out.push(c.to_string());
                }
            }
        }
    }
    out
}

/// 转发后端：接入真实 proxy（回放档下不会被调用）。
pub struct ForwardBackend {
    pub proxy: Arc<Proxy>,
}

#[async_trait]
impl LlmBackend for ForwardBackend {
    async fn stream(
        &self,
        ctx: BackendContext,
        _req: LlmRequest,
        raw: serde_json::Value,
    ) -> agent_cassette::common::helpers::error::Result<BackendStream> {
        let stream = self
            .proxy
            .router()
            .forward(
                &ctx.session_id,
                &ctx.request_id,
                &ctx.group,
                ctx.force_recording,
                raw,
            )
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}

pub async fn wait_ready(base: &str) {
    let client = reqwest::Client::new();
    for _ in 0..100 {
        if client.get(format!("{base}/healthz")).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("gateway did not become ready at {base}");
}

pub async fn create_test_upstreams(
    work: &std::path::Path,
    cfg: &TestConfig,
) -> Arc<dyn UpstreamService> {
    let input = test_upstream_input(cfg);
    write_test_upstream_catalog(work, cfg);
    let directory = create_operation_directory(&OperationDirectoryConfig {
        root: work.to_path_buf(),
    })
    .unwrap();
    create_upstream_service(input, &directory).await.unwrap()
}

fn test_upstream_input(cfg: &TestConfig) -> UpstreamInput {
    let kind = if cfg
        .proxy
        .provider
        .provider
        .eq_ignore_ascii_case("anthropic")
    {
        UpstreamKind::Anthropic
    } else {
        UpstreamKind::OpenaiCompatible
    };
    UpstreamInput {
        id: "default".to_string(),
        name: Some(cfg.proxy.provider.provider.clone()),
        kind,
        base_url: cfg.proxy.provider.api_base.clone(),
        default_model: cfg.proxy.provider.model.clone(),
        credential: Some(CredentialInput::Environment {
            name: cfg.proxy.provider.api_key_env.clone(),
        }),
        enabled: true,
        make_default: true,
    }
}

/// 写入生产格式的持久 Upstream catalog，供不验证 Provider 网络链路的流程测试使用。
/// 测试仍走真实存储恢复、真实进程和真实端口，不替换任何运行时组件。
pub fn write_test_upstream_catalog(work: &std::path::Path, cfg: &TestConfig) {
    let input = test_upstream_input(cfg);
    let kind = input.kind;
    let catalog_path = work.join("data/upstreams.json");
    std::fs::create_dir_all(catalog_path.parent().unwrap()).unwrap();
    std::fs::write(
        &catalog_path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "entries": [{
                "input": {
                    "id": input.id,
                    "name": input.name,
                    "kind": kind,
                    "base_url": input.base_url,
                    "default_model": input.default_model,
                    "credential": null,
                    "enabled": true,
                    "make_default": true
                },
                "credential": {
                    "source": "environment",
                    "name": cfg.proxy.provider.api_key_env
                },
                "models": [cfg.proxy.provider.model],
                "is_default": true
            }]
        }))
        .unwrap(),
    )
    .unwrap();
}

pub async fn start_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
) -> String {
    start_gateway_with_api_base(
        scripts_root,
        telemetry_path,
        port,
        shaping_mode,
        scripts,
        "http://127.0.0.1:9/v1",
    )
    .await
}

pub async fn start_gateway_with_api_base(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
    api_base: &str,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        shaping_mode,
        scripts,
        api_base,
        None,
        None,
        None,
    )
    .await
}

/// AcTrail 行为捕获变体：装配指向 actrailweb API 的捕获客户端。
pub async fn start_gateway_with_actrail(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    scripts: Vec<Script>,
    actrail_api: &str,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        scripts,
        "http://127.0.0.1:9/v1",
        Some(actrail_api.to_string()),
        None,
        None,
    )
    .await
}

/// MCP 网关变体：装配指定磁带根目录的 McpService。
pub async fn start_gateway_with_mcp(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    mcp_root: &std::path::Path,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        Vec::new(),
        "http://127.0.0.1:9/v1",
        None,
        Some(mcp_root.to_path_buf()),
        None,
    )
    .await
}

/// VCR 变体：装配配置驱动的 VcrService（Host 命中 upstreams 才拦截）。
pub async fn start_gateway_with_vcr(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    scripts: Vec<Script>,
    vcr: agent_cassette::vcr::VcrConfig,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        scripts,
        "http://127.0.0.1:9/v1",
        None,
        None,
        Some(vcr),
    )
    .await
}

async fn start_gateway_inner(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
    api_base: &str,
    actrail_api: Option<String>,
    mcp_root: Option<std::path::PathBuf>,
    vcr_config: Option<agent_cassette::vcr::VcrConfig>,
) -> String {
    // 运行时状态文件与脚本仓库同目录（work 根），测试间隔离。
    let state_file = scripts_root.parent().unwrap().join("control-state.json");
    let raw = base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        shaping_mode,
        state_file.to_str().unwrap(),
    );
    let cfg = parse_config(&raw.replace("http://127.0.0.1:9/v1", api_base));
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    for s in scripts {
        store.put_script(&s).unwrap();
    }
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(
        &cfg.recorder,
        store.clone(),
        sink.clone(),
        group_stores.clone(),
        sinks.clone(),
    )
    .unwrap();
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        ..RuntimePolicy::default()
    }));
    let upstreams = create_test_upstreams(scripts_root.parent().unwrap(), &cfg).await;
    let proxy = create_proxy(
        &cfg.proxy,
        upstreams.clone(),
        Some(recorder.recording()),
        Some(recorder.recording_hook()),
        policy.clone(),
        sink.clone(),
    )
    .unwrap();
    let replay = create_replay(&cfg.replay, store.clone(), policy.clone(), sink.clone()).unwrap();
    let default_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
    sinks
        .write()
        .unwrap()
        .insert("default".to_string(), default_sink.clone());
    let governance = proxy.governance();
    let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let default_entry = Arc::new(GroupEntry {
        id: "default".to_string(),
        policy: policy.clone(),
        replay,
        enabled_modes: RwLock::new(cfg.gateway.router.mode_enable.clone()),
        mixed: std::sync::OnceLock::new(),
    });
    let router = Arc::new(GroupRouter::new(default_entry, forward));
    let groups = Arc::new(GroupControl::new(
        router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores.clone(),
        sinks,
    ));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink.clone()));
    let state_handle = agent_cassette::control::state::create_state_handle(
        agent_cassette::control::state::StateStore::new(state_file),
        agent_cassette::control::state::ControlState::default(),
    );
    let script_control = create_script_control_with_updates(
        &ScriptControlConfig::default(),
        store.clone(),
        group_stores,
        recorder.hook_plan_admin(),
        Some(sink.clone()),
        Some(default_sink),
    );
    let account_control =
        create_account_control(&AccountControlConfig::default(), create_vault(), upstreams);
    let gateway = Gateway::new(
        &cfg.gateway,
        router,
        groups,
        auth,
        edge,
        governance,
        telemetry.clone(),
        script_control,
        state_handle,
        account_control,
    );
    let gateway = match actrail_api {
        Some(api_url) => gateway.with_actrail_capture(Arc::new(
            agent_cassette::recorder::actrail::ActrailWebClient::new(
                &agent_cassette::recorder::actrail::ActrailCaptureConfig {
                    api_url,
                    timeout_ms: 5000,
                },
            ),
        )),
        None => gateway,
    };
    let gateway = match mcp_root {
        Some(root) => gateway.with_mcp(agent_cassette::mcp::McpService::new(
            agent_cassette::mcp::McpStore::new(root),
            "recorded".to_string(),
        )),
        None => gateway,
    };
    let gateway = match vcr_config {
        Some(config) => {
            let edge = Arc::new(EdgeTelemetry::new(sink.clone()));
            gateway.with_vcr(Arc::new(
                agent_cassette::vcr::VcrService::new(config, edge).unwrap(),
            ))
        }
        None => gateway,
    };
    let gateway = Arc::new(gateway);
    let server = gateway.bind().await.unwrap();
    tokio::spawn(async move {
        let _ = server.serve().await;
    });
    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base).await;
    base
}

pub async fn measure_chunk_offsets(resp: reqwest::Response) -> Vec<u64> {
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let start = std::time::Instant::now();
    let mut first: Option<u64> = None;
    let mut measured = Vec::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.unwrap();
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data: ") {
                let data = data.trim();
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                    if v["choices"][0]["delta"]["content"].as_str().is_some() {
                        let ms = start.elapsed().as_millis() as u64;
                        let base = *first.get_or_insert(ms);
                        measured.push(ms - base);
                    }
                }
            }
        }
    }
    measured
}

pub async fn first_content_chunk_ms(
    client: &reqwest::Client,
    url: &str,
    ttft_override: Option<u32>,
) -> u64 {
    let start = std::time::Instant::now();
    let mut req = client.post(url).json(&serde_json::json!({
        "model": "GLM-5.2",
        "messages": [{"role": "user", "content": "hello world"}],
        "stream": true
    }));
    if let Some(ttft) = ttft_override {
        req = req.header("x-mockllm-ttft-ms", ttft.to_string());
    }
    let resp = req.send().await.unwrap();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.unwrap();
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data: ") {
                let data = data.trim();
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                    if v["choices"][0]["delta"]["content"].as_str().is_some() {
                        return start.elapsed().as_millis() as u64;
                    }
                }
            }
        }
    }
    start.elapsed().as_millis() as u64
}

pub fn group_chat_body() -> serde_json::Value {
    serde_json::json!({
        "model": "GLM-5.2",
        "messages": [{"role": "user", "content": "hello world"}],
        "stream": true
    })
}

/// 带绝对到达时刻的最小录制轨迹（画像/录制字段落盘测试用）。
pub fn sample_trajectory(
    session_id: &str,
    started_at_us: Option<u64>,
) -> agent_cassette::recorder::session::Trajectory {
    agent_cassette::recorder::session::Trajectory {
        started_at_us,
        session_id: session_id.to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: agent_cassette::common::contracts::request::NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: format!("sig-{session_id}"),
            has_tools: false,
        },
        request_raw: None,
        chunks: vec![agent_cassette::recorder::session::ChunkRecord {
            raw: None,
            delta: "hi".to_string(),
            ts_ms: 5,
            tool_calls: vec![],
        }],
        ttft_ms: 5,
        tpot_ms: Some(1.0),
        prompt_tokens: Some(10),
        cached_tokens: None,
        output_tokens: Some(2),
        output_duration_us: Some(5_000),
        total_duration_us: Some(20_000),
        finish_reason: Some("stop".to_string()),
        hook_operation: None,
    }
}

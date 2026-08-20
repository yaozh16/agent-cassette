//! 容器级真实端到端回归测试（真实进程 / 真实端口，禁止任何 Mock）。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::protocol::{ChatMessage, LlmRequest};
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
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
[replay.matcher]
strategy = "prefix"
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
                chunks: vec![
                    RecordedChunk {
                        delta: "你".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                    RecordedChunk {
                        delta: "好".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                ],
                ttft_ms: 5,
                tpot_ms: Some(5),
                finish_reason: Some("stop".to_string()),
            },
            weight: 1.0,
        }],
        request_raw: Some(LlmRequest {
            model: "GLM-5.2".to_string(),
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: Some("hello world".to_string()),
                ..Default::default()
            }],
            stream: true,
            temperature: None,
            max_tokens: None,
            tools: None,
        }),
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
pub async fn start_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
) -> String {
    // 运行时状态文件与脚本仓库同目录（work 根），测试间隔离。
    let state_file = scripts_root.parent().unwrap().join("control-state.json");
    let cfg = parse_config(&base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        shaping_mode,
        state_file.to_str().unwrap(),
    ));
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
    let proxy = create_proxy(&cfg.proxy, Some(recorder), policy.clone(), sink.clone()).unwrap();
    let replay = create_replay(&cfg.replay, store.clone(), policy.clone(), sink.clone()).unwrap();
    let default_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
    sinks
        .write()
        .unwrap()
        .insert("default".to_string(), default_sink);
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
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let state_handle = agent_cassette::control::state::create_state_handle(
        agent_cassette::control::state::StateStore::new(state_file),
        agent_cassette::control::state::ControlState::default(),
    );
    let gateway = Arc::new(Gateway::new(
        &cfg.gateway,
        router,
        groups,
        auth,
        edge,
        governance,
        telemetry.clone(),
        create_script_control(&ScriptControlConfig::default(), store.clone(), group_stores),
        state_handle,
    ));
    let serve = gateway.clone();
    tokio::spawn(async move {
        let _ = serve.serve().await;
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

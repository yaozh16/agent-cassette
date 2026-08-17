//! 容器级真实端到端回归测试（真实进程 / 真实端口，禁止任何 Mock）。

use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::protocol::{ChatMessage, LlmRequest};
use agent_cassette::common::contracts::request::NormalizedRequest;
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::mixed::MixedBackend;
use agent_cassette::gateway::router::{BackendContext, BackendStream, LlmBackend};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::{Gateway, GatewayConfig, ModeRouter};
use agent_cassette::proxy::{create_proxy, Proxy, ProxyConfig};
use agent_cassette::recorder::session::{ChunkRecord, Trajectory};
use agent_cassette::recorder::{create_recorder, RecorderConfig};
use agent_cassette::replay::calibrate::{drift_report, run_timing_calibration, CalibrationConfig};
use agent_cassette::replay::{create_replay, ReplayConfig};
use agent_cassette::script_store::{create_store, ScriptStoreConfig};
use agent_cassette::telemetry::{start_telemetry, TelemetryConfig};
use async_trait::async_trait;
use futures::StreamExt;

#[derive(serde::Deserialize)]
struct TestConfig {
    gateway: GatewayConfig,
    proxy: ProxyConfig,
    recorder: RecorderConfig,
    replay: ReplayConfig,
    script_store: ScriptStoreConfig,
    telemetry: TelemetryConfig,
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("agent-cassette-e2e-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn base_toml(port: u16, script_root: &str, telemetry_path: &str, shaping_mode: &str) -> String {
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
[replay.telemetry]

[script_store]
root = "{script_root}"
[control.runtime]
[control.script]
[control.account]
[telemetry]
export_path = "{telemetry_path}"
buffer_capacity = 64
"#
    )
}

fn parse_config(raw: &str) -> TestConfig {
    toml::from_str(raw).expect("parse test config")
}

fn sample_script() -> Script {
    Script {
        meta: ScriptMeta {
            id: "s1".to_string(),
            name: "sample".to_string(),
            version: 1,
            created_at_us: 0,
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

fn chunk_contents(text: &str) -> Vec<String> {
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
struct ForwardBackend {
    proxy: Arc<Proxy>,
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
            .forward(&ctx.session_id, &ctx.request_id, raw)
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}

async fn wait_ready(base: &str) {
    let client = reqwest::Client::new();
    for _ in 0..100 {
        if client.get(format!("{base}/healthz")).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("gateway did not become ready at {base}");
}

#[tokio::test]
async fn replay_through_gateway_returns_scripted_stream() {
    let work = temp_dir("replay");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let cfg = parse_config(&base_toml(
        port,
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));

    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    store.put_script(&sample_script()).unwrap();

    let recorder = create_recorder(&cfg.recorder, store.clone(), sink.clone()).unwrap();
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        ..RuntimePolicy::default()
    }));
    let proxy = create_proxy(&cfg.proxy, Some(recorder), policy.clone(), sink.clone()).unwrap();
    let replay = create_replay(&cfg.replay, store.clone(), policy.clone(), sink.clone()).unwrap();

    let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let mixed: Arc<dyn LlmBackend> = Arc::new(MixedBackend::new(forward.clone(), policy.clone()));
    let replay_backend: Arc<dyn LlmBackend> = replay;
    let router = Arc::new(ModeRouter::new(forward, mixed, replay_backend, policy));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let gateway = Arc::new(Gateway::new(&cfg.gateway, router, auth, edge));

    let serve = gateway.clone();
    tokio::spawn(async move {
        let _ = serve.serve().await;
    });

    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base).await;

    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .header("x-session-id", "e2e-session")
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "hello world"}],
            "stream": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let text = resp.text().await.unwrap();
    assert!(text.contains("data: [DONE]"), "missing done marker: {text}");
    assert!(text.contains("你"), "missing first chunk: {text}");
    assert!(text.contains("好"), "missing second chunk: {text}");

    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let telemetry_content = std::fs::read_to_string(&telemetry_path).unwrap_or_default();
    assert!(
        telemetry_content.contains("replay.match"),
        "missing replay.match telemetry"
    );
    assert!(
        telemetry_content.contains("e2e-session"),
        "missing session correlation"
    );
}

#[tokio::test]
async fn recorder_produces_versioned_script() {
    let work = temp_dir("recorder");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let cfg = parse_config(&base_toml(
        port,
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));

    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let recorder = create_recorder(&cfg.recorder, store.clone(), sink).unwrap();

    let traj = Trajectory {
        session_id: "rec-session-1".to_string(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "hello recorded".to_string(),
            has_tools: false,
        },
        request_raw: None,
        chunks: vec![
            ChunkRecord {
                delta: "A".to_string(),
                ts_ms: 10,
                tool_calls: vec![],
            },
            ChunkRecord {
                delta: "B".to_string(),
                ts_ms: 30,
                tool_calls: vec![],
            },
        ],
        ttft_ms: 10,
        tpot_ms: Some(20),
        finish_reason: Some("stop".to_string()),
    };

    let first = recorder.record_trajectory(traj.clone()).await.unwrap();
    assert_eq!(first.meta.version, 1);
    let second = recorder.record_trajectory(traj).await.unwrap();
    assert_eq!(second.meta.version, 2);

    let loaded = store.get_script(&first.meta.id, None).unwrap();
    assert_eq!(loaded.meta.version, 2);
    assert_eq!(loaded.nodes.len(), 1);
    assert_eq!(loaded.nodes[0].response.chunks.len(), 2);
}

async fn start_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
) -> String {
    let cfg = parse_config(&base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        shaping_mode,
    ));
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    for s in scripts {
        store.put_script(&s).unwrap();
    }
    let recorder = create_recorder(&cfg.recorder, store.clone(), sink.clone()).unwrap();
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        ..RuntimePolicy::default()
    }));
    let proxy = create_proxy(&cfg.proxy, Some(recorder), policy.clone(), sink.clone()).unwrap();
    let replay = create_replay(&cfg.replay, store.clone(), policy.clone(), sink.clone()).unwrap();
    let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let mixed: Arc<dyn LlmBackend> = Arc::new(MixedBackend::new(forward.clone(), policy.clone()));
    let replay_backend: Arc<dyn LlmBackend> = replay;
    let router = Arc::new(ModeRouter::new(forward, mixed, replay_backend, policy));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let gateway = Arc::new(Gateway::new(&cfg.gateway, router, auth, edge));
    let serve = gateway.clone();
    tokio::spawn(async move {
        let _ = serve.serve().await;
    });
    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base).await;
    base
}

async fn measure_chunk_offsets(resp: reqwest::Response) -> Vec<u64> {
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

async fn first_content_chunk_ms(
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

#[tokio::test]
async fn timing_calibration_reports_error() {
    let report = run_timing_calibration(&CalibrationConfig {
        samples: 30,
        interval_ms: 5,
    })
    .await;
    assert_eq!(report.samples, 30);
    assert!(
        report.p99_error_ms < 50.0,
        "p99 timing error {} too high",
        report.p99_error_ms
    );
}

#[tokio::test]
async fn recorded_shaping_drift_is_small() {
    let work = temp_dir("drift");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let script = Script {
        meta: ScriptMeta {
            id: "drift1".to_string(),
            name: "drift".to_string(),
            version: 1,
            created_at_us: 0,
            source_session: None,
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![ScriptNode {
            match_key: MatchKey::Prefix("drift".to_string()),
            response: RecordedResponseData {
                chunks: vec![
                    RecordedChunk {
                        delta: "a".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                    RecordedChunk {
                        delta: "b".to_string(),
                        ts_ms: 20,
                        tool_calls: vec![],
                    },
                    RecordedChunk {
                        delta: "c".to_string(),
                        ts_ms: 40,
                        tool_calls: vec![],
                    },
                ],
                ttft_ms: 0,
                tpot_ms: Some(20),
                finish_reason: Some("stop".to_string()),
            },
            weight: 1.0,
        }],
        request_raw: None,
    };
    let base = start_gateway(&scripts, &telemetry_path, port, "recorded", vec![script]).await;
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "drift test"}],
            "stream": true
        }))
        .send()
        .await
        .unwrap();
    let measured = measure_chunk_offsets(resp).await;
    let report = drift_report(&[0, 20, 40], &measured);
    assert_eq!(report.chunk_count, 3);
    assert!(
        report.max_drift_ms < 150.0,
        "max drift {} too high (measured {:?})",
        report.max_drift_ms,
        measured
    );
}

#[tokio::test]
async fn concurrent_replay_is_deterministic() {
    let work = temp_dir("concurrent");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        port,
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let mut tasks = Vec::new();
    for _ in 0..100 {
        let client = client.clone();
        let url = format!("{base}/v1/chat/completions");
        tasks.push(tokio::spawn(async move {
            client
                .post(&url)
                .json(&serde_json::json!({
                    "model": "GLM-5.2",
                    "messages": [{"role": "user", "content": "hello world"}],
                    "stream": true
                }))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
        }));
    }
    let mut texts = Vec::new();
    for task in tasks {
        texts.push(task.await.unwrap());
    }
    let first_contents = chunk_contents(&texts[0]);
    assert_eq!(first_contents, vec!["你".to_string(), "好".to_string()]);
    for t in &texts {
        assert!(t.contains("data: [DONE]"));
        assert_eq!(
            chunk_contents(t),
            first_contents,
            "replay content not deterministic"
        );
    }
}

#[tokio::test]
async fn script_cross_provider_roundtrip() {
    let work = temp_dir("roundtrip");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));
    let store = create_store(&cfg.script_store).unwrap();
    let control = create_script_control(&ScriptControlConfig {}, store.clone());

    let v1 = control.import_script(sample_script()).unwrap();
    assert_eq!(v1.meta.version, 1);

    let openai_json = control.export_script("s1", "openai").unwrap();
    let anthropic_json = control.export_script("s1", "anthropic").unwrap();
    assert_eq!(anthropic_json["provider"].as_str(), Some("anthropic"));
    assert!(anthropic_json["messages"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert_eq!(openai_json["provider"].as_str(), Some("openai"));

    let v2 = control
        .import_script_json(&anthropic_json, "anthropic")
        .unwrap();
    assert_eq!(v2.meta.version, 2);
    assert_eq!(v2.nodes.len(), 1);
    assert_eq!(v2.nodes[0].response.chunks.len(), 2);

    store.delete_script("s1").unwrap();
    assert!(store.list_meta().unwrap().is_empty());
}

#[tokio::test]
async fn per_stream_shaping_override_works() {
    let work = temp_dir("override");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        port,
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let url = format!("{base}/v1/chat/completions");

    // 预热连接
    let _ = first_content_chunk_ms(&client, &url, None).await;
    let fast = first_content_chunk_ms(&client, &url, Some(30)).await;
    let slow = first_content_chunk_ms(&client, &url, Some(200)).await;
    assert!(fast >= 15, "fast ttft too low: {fast}");
    assert!(slow >= 100, "slow ttft too low: {slow}");
    assert!(
        slow.saturating_sub(fast) >= 80,
        "per-stream override not effective: fast={fast} slow={slow}"
    );
}

#[tokio::test]
async fn error_code_injection_via_policy() {
    let work = temp_dir("errcode");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        port,
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let url = format!("{base}/v1/chat/completions");

    let policy_with_error = serde_json::json!({
        "mode": "replay",
        "seed": 42,
        "shaping": {"mode": "direct", "direct": {"ttft_ms": 5, "tpot_ms": 5}},
        "fault": {"enabled": false, "error_code": "rate_limit_exceeded"},
        "proxy": {"recording": false}
    });
    let status = client
        .put(format!("{base}/internal/policy"))
        .json(&policy_with_error)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, 204);

    let body = client
        .post(&url)
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "hello world"}],
            "stream": true
        }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        body.contains("rate_limit_exceeded"),
        "missing injected error: {body}"
    );
    assert!(
        !body.contains("你"),
        "unexpected content on injected error: {body}"
    );

    let policy_clean = serde_json::json!({
        "mode": "replay",
        "seed": 42,
        "shaping": {"mode": "direct", "direct": {"ttft_ms": 5, "tpot_ms": 5}},
        "fault": {"enabled": false},
        "proxy": {"recording": false}
    });
    client
        .put(format!("{base}/internal/policy"))
        .json(&policy_clean)
        .send()
        .await
        .unwrap();
    let body = client
        .post(&url)
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "hello world"}],
            "stream": true
        }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        body.contains("你"),
        "normal replay broken after policy reset: {body}"
    );
}

#[tokio::test]
async fn large_prefix_match_uses_index() {
    let work = temp_dir("largeprefix");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let big_prefix = "A".repeat(100_000);
    let script = Script {
        meta: ScriptMeta {
            id: "big".to_string(),
            name: "big".to_string(),
            version: 1,
            created_at_us: 0,
            source_session: None,
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![ScriptNode {
            match_key: MatchKey::Prefix(big_prefix.clone()),
            response: RecordedResponseData {
                chunks: vec![RecordedChunk {
                    delta: "matched".to_string(),
                    ts_ms: 0,
                    tool_calls: vec![],
                }],
                ttft_ms: 0,
                tpot_ms: None,
                finish_reason: Some("stop".to_string()),
            },
            weight: 1.0,
        }],
        request_raw: None,
    };
    let base = start_gateway(&scripts, &telemetry_path, port, "direct", vec![script]).await;
    let client = reqwest::Client::new();
    let start = std::time::Instant::now();
    let content = format!("{big_prefix}query");
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": content}],
            "stream": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let text = resp.text().await.unwrap();
    let elapsed = start.elapsed().as_millis();
    assert!(text.contains("matched"), "100K prefix did not match");
    assert!(
        elapsed < 2000,
        "100K prefix match took too long: {elapsed}ms"
    );
}

#[tokio::test]
async fn calibration_api_returns_report() {
    let work = temp_dir("calapi");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        port,
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{base}/internal/calibration"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert!(body["samples"].as_u64().unwrap_or(0) > 0);
    assert!(body["p99_error_ms"].is_number());
}

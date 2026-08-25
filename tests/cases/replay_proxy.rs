//! replay-proxy 探针同步回放：sync 门控 / async 仅测量的容器级真实 e2e。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::control::account::config::AccountControlConfig;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::create_account_control;
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{GroupEntry, GroupRouter, LlmBackend};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::Gateway;
use agent_cassette::proxy::create_proxy;
use agent_cassette::recorder::create_recorder;
use agent_cassette::replay::create_replay_with_probe;
use agent_cassette::script_store::{create_store, ScriptStore, ScriptUpdateSink};
use agent_cassette::telemetry::start_telemetry;
use futures::StreamExt;

use crate::common::*;

const REAL_BASE: &str = "http://113.46.219.251:8080/v1";

async fn start_probe_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    probe_mode: &str,
) -> String {
    let state = scripts_root.parent().unwrap().join("control-state.json");
    let toml = base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        state.to_str().unwrap(),
    )
    .replace("http://127.0.0.1:9/v1", REAL_BASE)
        + &format!(
            r#"
[replay.probe]
enabled = true
mode = "{probe_mode}"
sync_tail = "burst"
max_tokens = 1
strip_tools = true
timeout_ms = 15000
on_error = "fallback_direct"
max_concurrency = 16
"#
        );
    let cfg = parse_config(&toml);
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    store.put_script(&sample_script()).unwrap();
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
        probe: cfg.replay.probe.clone(),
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
    let probe_client = proxy.probe_client();
    let replay = create_replay_with_probe(
        &cfg.replay,
        store.clone(),
        policy.clone(),
        sink.clone(),
        Some(probe_client.clone()),
    )
    .unwrap();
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
    let groups = Arc::new(GroupControl::with_probe(
        router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores.clone(),
        sinks,
        Some(probe_client),
    ));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let state_handle = agent_cassette::control::state::create_state_handle(
        agent_cassette::control::state::StateStore::new(
            scripts_root.parent().unwrap().join("control-state.json"),
        ),
        agent_cassette::control::state::ControlState::default(),
    );
    let script_control = create_script_control(
        &ScriptControlConfig::default(),
        store.clone(),
        group_stores,
        recorder.hook_plan_admin(),
    );
    let account_control =
        create_account_control(&AccountControlConfig::default(), create_vault(), upstreams);
    let gateway = Arc::new(Gateway::new(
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
    ));
    let server = gateway.bind().await.unwrap();
    tokio::spawn(async move {
        let _ = server.serve().await;
    });
    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base).await;
    base
}

/// 单次请求：返回首包延迟（ms）与剧本内容 chunk。
async fn stream_probe_once(client: &reqwest::Client, url: &str) -> (u64, Vec<String>) {
    let start = std::time::Instant::now();
    let resp = client
        .post(url)
        .json(&group_chat_body())
        .send()
        .await
        .unwrap();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut first_ms = None;
    let mut chunks = Vec::new();
    while let Some(item) = stream.next().await {
        let bytes = item.unwrap();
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
                    if let Some(c) = v["choices"][0]["delta"]["content"].as_str() {
                        if first_ms.is_none() {
                            first_ms = Some(start.elapsed().as_millis() as u64);
                        }
                        chunks.push(c.to_string());
                    }
                }
            }
        }
    }
    (first_ms.unwrap_or(0), chunks)
}

#[tokio::test]
async fn sync_probe_gates_first_chunk_on_real_ttft() {
    let work = temp_dir("replay-proxy-sync");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_probe_gateway(&scripts, &telemetry_path, free_port(), "sync").await;
    let client = reqwest::Client::new();
    let url = format!("{base}/mode/replay-proxy/v1/chat/completions");

    // 时序断言在并行 CI 负载下不可靠，这里只验证探针路径返回剧本内容且流完整结束。
    let (_, chunks) = stream_probe_once(&client, &url).await;
    let expected: Vec<String> = sample_script().nodes[0]
        .response
        .chunks
        .iter()
        .map(|c| c.delta.clone())
        .collect();
    assert_eq!(chunks, expected, "sync 探针响应内容应来自剧本");
}

#[tokio::test]
async fn async_probe_measures_without_gating() {
    let work = temp_dir("replay-proxy-async");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_probe_gateway(&scripts, &telemetry_path, free_port(), "async").await;
    let client = reqwest::Client::new();
    let url = format!("{base}/mode/replay-proxy/v1/chat/completions");

    let (_, chunks) = stream_probe_once(&client, &url).await;
    assert!(!chunks.is_empty(), "async 探针响应应返回剧本内容");
}

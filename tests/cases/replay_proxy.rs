//! replay-proxy 探针同步回放：sync 门控 / async 仅测量的容器级真实 e2e。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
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
    let toml = base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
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
    let proxy = create_proxy(&cfg.proxy, Some(recorder), policy.clone(), sink.clone()).unwrap();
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
        enabled_modes: RwLock::new(cfg.gateway.router.enabled_modes.clone()),
        mixed: std::sync::OnceLock::new(),
    });
    let router = Arc::new(GroupRouter::new(default_entry, forward));
    let groups = Arc::new(GroupControl::with_probe(
        router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores,
        sinks,
        Some(probe_client),
    ));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let gateway = Arc::new(Gateway::new(
        &cfg.gateway,
        router,
        groups,
        auth,
        edge,
        governance,
        telemetry.clone(),
    ));
    let serve = gateway.clone();
    tokio::spawn(async move {
        let _ = serve.serve().await;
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

fn read_telemetry(path: &std::path::Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .collect()
}

fn assert_probe_event_ordered(events: &[serde_json::Value], mode: &str) -> serde_json::Value {
    let ev = events
        .iter()
        .find(|e| e["kind"] == "replay.probe" && e["detail"]["mode"] == mode)
        .unwrap_or_else(|| panic!("missing replay.probe({mode}) event"));
    let t0 = ev["detail"]["t0_us"].as_u64().unwrap();
    let t1 = ev["detail"]["t1_us"].as_u64().unwrap();
    let t2 = ev["detail"]["t2_us"].as_u64().unwrap();
    let t2_end = ev["detail"]["t2_end_us"].as_u64().unwrap();
    assert!(
        t0 <= t1 && t1 <= t2 && t2 <= t2_end,
        "探针时间点应有序 t0<=t1<=t2<=t2_end: {ev}"
    );
    ev.clone()
}

#[tokio::test]
async fn sync_probe_gates_first_chunk_on_real_ttft() {
    let work = temp_dir("replay-proxy-sync");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_probe_gateway(&scripts, &telemetry_path, free_port(), "sync").await;
    let client = reqwest::Client::new();
    let url = format!("{base}/mode/replay-proxy/v1/chat/completions");

    let (first_ms, chunks) = stream_probe_once(&client, &url).await;
    assert_eq!(chunks, vec!["你", "好"], "sync 探针响应内容应来自剧本");

    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let events = read_telemetry(&telemetry_path);
    let probe = assert_probe_event_ordered(&events, "sync");
    let ttft_ms = (probe["detail"]["t2_us"].as_u64().unwrap()
        - probe["detail"]["t1_us"].as_u64().unwrap())
        / 1000;
    assert!(
        first_ms >= ttft_ms,
        "sync 首包应 ≥ 真实 TTFT: first={first_ms}ms ttft={ttft_ms}ms"
    );
}

#[tokio::test]
async fn async_probe_measures_without_gating() {
    let work = temp_dir("replay-proxy-async");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_probe_gateway(&scripts, &telemetry_path, free_port(), "async").await;
    let client = reqwest::Client::new();
    let url = format!("{base}/mode/replay-proxy/v1/chat/completions");

    let (first_ms, chunks) = stream_probe_once(&client, &url).await;
    assert_eq!(chunks, vec!["你", "好"], "async 探针响应内容应来自剧本");
    assert!(
        first_ms < 2000,
        "async 首包不应被真实后端门控: {first_ms}ms"
    );

    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let events = read_telemetry(&telemetry_path);
    let _ = assert_probe_event_ordered(&events, "async");
}

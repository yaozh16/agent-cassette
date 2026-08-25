//! 剧本缺失回退转发（UC-17）：replay miss → 真实转发链路的 container 级真实 e2e。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::control::account::config::AccountControlConfig;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::create_account_control;
use agent_cassette::control::create_script_control;
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::ScriptControlConfig;
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{GroupEntry, GroupRouter, LlmBackend};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::Gateway;
use agent_cassette::proxy::create_proxy;
use agent_cassette::recorder::create_recorder;
use agent_cassette::replay::create_replay_with_fallback;
use agent_cassette::script_store::{create_store, ScriptStore, ScriptUpdateSink};
use agent_cassette::telemetry::start_telemetry;

use crate::common::*;

const REAL_BASE: &str = "http://113.46.219.251:8080/v1";

async fn start_fallback_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    on_miss: &str,
) -> String {
    let toml = base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        scripts_root
            .parent()
            .unwrap()
            .join("control-state.json")
            .to_str()
            .unwrap(),
    )
    .replace("http://127.0.0.1:9/v1", REAL_BASE)
        + &format!(
            r#"
[replay.fallback]
on_miss = "{on_miss}"
"#
        );
    let cfg = parse_config(&toml);
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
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
    let hook_plan_admin = recorder.hook_plan_admin();
    let upstreams = create_test_upstreams(scripts_root.parent().unwrap(), &cfg).await;
    let account_control = create_account_control(
        &AccountControlConfig::default(),
        create_vault(),
        upstreams.clone(),
    );
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        fallback: cfg.replay.fallback.clone(),
        ..RuntimePolicy::default()
    }));
    let proxy = create_proxy(
        &cfg.proxy,
        upstreams,
        Some(recorder.recording()),
        Some(recorder.recording_hook()),
        policy.clone(),
        sink.clone(),
    )
    .unwrap();
    let probe_client = proxy.probe_client();
    let governance = proxy.governance();
    let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let replay = create_replay_with_fallback(
        &cfg.replay,
        store.clone(),
        policy.clone(),
        sink.clone(),
        Some(probe_client.clone()),
        Some(Arc::clone(&forward)),
    )
    .unwrap();
    let default_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
    sinks
        .write()
        .unwrap()
        .insert("default".to_string(), default_sink);
    let default_entry = Arc::new(GroupEntry {
        id: "default".to_string(),
        policy: policy.clone(),
        replay,
        enabled_modes: RwLock::new(cfg.gateway.router.mode_enable.clone()),
        mixed: std::sync::OnceLock::new(),
    });
    let router = Arc::new(GroupRouter::new(default_entry, forward.clone()));
    let groups = Arc::new(GroupControl::with_fallback(
        router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores.clone(),
        sinks,
        Some(probe_client),
        Some(forward),
    ));
    let script_control = create_script_control(
        &ScriptControlConfig {},
        store.clone(),
        group_stores,
        hook_plan_admin,
    );
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink));
    let state_handle = agent_cassette::control::state::create_state_handle(
        agent_cassette::control::state::StateStore::new(
            scripts_root.parent().unwrap().join("control-state.json"),
        ),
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
        script_control,
        state_handle,
        account_control,
    ));
    let server = gateway.bind().await.unwrap();
    let base = server.endpoint().to_string();
    tokio::spawn(async move {
        let _ = server.serve().await;
    });
    wait_ready(&base).await;
    base
}

#[tokio::test]
async fn miss_fallback_forwards_to_real_provider() {
    let work = temp_dir("fallback-forward");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_fallback_gateway(&scripts, &telemetry_path, free_port(), "forward").await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&group_chat_body())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "miss 应回退真实转发");
    let text = resp.text().await.unwrap();
    let mut chunk_seen = false;
    let mut done_seen = false;
    for line in text.lines() {
        if let Some(data) = line.strip_prefix("data: ") {
            let data = data.trim();
            if data == "[DONE]" {
                done_seen = true;
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                let delta = &v["choices"][0]["delta"];
                if delta["content"].as_str().is_some()
                    || delta["reasoning_content"].as_str().is_some()
                {
                    chunk_seen = true;
                }
            }
        }
    }
    assert!(chunk_seen, "回退转发应返回真实内容 chunk: {text}");
    assert!(done_seen, "回退转发应保留完整 SSE [DONE] 尾帧: {text}");

    // telemetry 应包含 replay.fallback（reason=no_match），可按 request_id 关联
    let events: serde_json::Value = client
        .get(format!("{base}/internal/telemetry?limit=200"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let arr = events.as_array().expect("telemetry list");
    assert!(
        arr.iter()
            .any(|e| e["kind"] == "replay.fallback" && e["detail"]["reason"] == "no_match"),
        "missing replay.fallback event: {events}"
    );
}

#[tokio::test]
async fn miss_keeps_502_when_fallback_disabled() {
    let work = temp_dir("fallback-error");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_fallback_gateway(&scripts, &telemetry_path, free_port(), "error").await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&group_chat_body())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502, "默认 on_miss=error 应保持 502");
}

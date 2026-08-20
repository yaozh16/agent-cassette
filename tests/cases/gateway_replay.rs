use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::protocol::{ToolCall, ToolFunction};
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{GroupEntry, GroupRouter, LlmBackend};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::Gateway;
use agent_cassette::proxy::create_proxy;
use agent_cassette::recorder::create_recorder;
use agent_cassette::replay::calibrate::drift_report;
use agent_cassette::replay::create_replay;
use agent_cassette::script_store::{create_store, ScriptStore, ScriptUpdateSink};
use agent_cassette::telemetry::start_telemetry;

use crate::common::*;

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
        work.join("control-state.json").to_str().unwrap(),
    ));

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
        agent_cassette::control::state::StateStore::new(work.join("control-state.json")),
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
            node_count: 1,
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
            node_count: 1,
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
async fn session_url_controls_record_session_id() {
    let work = temp_dir("sessionurl");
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
    let body = group_chat_body();

    // 回放档：x-session-id 头仍可用于遥测关联
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .header("x-session-id", "hdr-session")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // session 路径仅录制模式存在：回放档应 404
    let resp = client
        .post(format!(
            "{base}/mode/replay/sessions/demo-001/v1/chat/completions"
        ))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404, "session 路径仅录制模式存在");

    // 录制档：URL session 路径存在（provider 不可达 -> 502）
    let resp = client
        .post(format!(
            "{base}/mode/record/sessions/rec-session-1/v1/chat/completions"
        ))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);

    // 服务组录制 session
    let resp = client
        .post(format!("{base}/internal/groups"))
        .json(&serde_json::json!({"id": "g1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let resp = client
        .post(format!(
            "{base}/groups/g1/record/sessions/grp-session/v1/chat/completions"
        ))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);
}

#[tokio::test]
async fn invalid_session_and_group_ids_rejected() {
    let work = temp_dir("idcheck");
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
    let body = group_chat_body();

    // session 路径穿越（URL 解码后的 ../..）
    let resp = client
        .post(format!(
            "{base}/mode/record/sessions/..%2F..%2Fevil/v1/chat/completions"
        ))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400, "路径穿越 session 应被拒绝");

    // x-session-id 头同样校验
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .header("x-session-id", "../evil")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400, "非法 x-session-id 应被拒绝");

    // 服务组 id 路径穿越
    let resp = client
        .post(format!("{base}/internal/groups"))
        .json(&serde_json::json!({"id": "../evil"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400, "非法服务组 id 应被拒绝");
}

/// 工具调用片段回放必须还原真实流式结构：首片段带 id/name，
/// 续片段（录制时 id/name 为空）输出 null，否则 xiaoo 客户端
/// 会把续片段误判为新工具调用、无法累积 arguments。
#[tokio::test]
async fn tool_call_fragments_replay_with_null_id_name() {
    let work = temp_dir("toolcall-replay");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let script = Script {
        meta: ScriptMeta {
            id: "toolcall1".to_string(),
            name: "toolcall".to_string(),
            version: 1,
            created_at_us: 0,
            node_count: 1,
            source_session: None,
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![ScriptNode {
            match_key: MatchKey::Prefix("list files".to_string()),
            response: RecordedResponseData {
                chunks: vec![
                    RecordedChunk {
                        delta: String::new(),
                        ts_ms: 0,
                        tool_calls: vec![ToolCall {
                            id: "call_abc".to_string(),
                            function: ToolFunction {
                                name: "bash".to_string(),
                                arguments: String::new(),
                            },
                        }],
                    },
                    RecordedChunk {
                        delta: String::new(),
                        ts_ms: 5,
                        tool_calls: vec![ToolCall {
                            id: String::new(),
                            function: ToolFunction {
                                name: String::new(),
                                arguments: "ls -la".to_string(),
                            },
                        }],
                    },
                    RecordedChunk {
                        delta: String::new(),
                        ts_ms: 10,
                        tool_calls: vec![ToolCall {
                            id: String::new(),
                            function: ToolFunction {
                                name: String::new(),
                                arguments: " && pwd".to_string(),
                            },
                        }],
                    },
                ],
                ttft_ms: 0,
                tpot_ms: None,
                finish_reason: Some("tool_calls".to_string()),
            },
            weight: 1.0,
        }],
        request_raw: None,
    };
    let base = start_gateway(&scripts, &telemetry_path, port, "direct", vec![script]).await;
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "list files please"}],
            "stream": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let text = resp.text().await.unwrap();
    assert!(text.contains("data: [DONE]"), "missing done marker: {text}");

    let mut calls: Vec<serde_json::Value> = Vec::new();
    for line in text.lines() {
        if let Some(data) = line.strip_prefix("data: ") {
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(tc) = v["choices"][0]["delta"]["tool_calls"].as_array() {
                    calls.extend(tc.iter().cloned());
                }
            }
        }
    }
    assert_eq!(calls.len(), 3, "续片段不得被丢弃: {text}");
    assert_eq!(calls[0]["id"].as_str(), Some("call_abc"));
    assert_eq!(calls[0]["function"]["name"].as_str(), Some("bash"));
    assert_eq!(calls[0]["function"]["arguments"].as_str(), Some(""));
    // 续片段 id/name 必须为 null（缺失），输出空串会被 xiaoo 误判为新工具调用
    assert!(
        calls[1]["id"].is_null(),
        "continuation id 应为 null: {}",
        calls[1]
    );
    assert!(
        calls[1]["function"]["name"].is_null(),
        "continuation name 应为 null: {}",
        calls[1]
    );
    assert_eq!(calls[1]["function"]["arguments"].as_str(), Some("ls -la"));
    assert!(calls[2]["id"].is_null());
    assert!(calls[2]["function"]["name"].is_null());
    assert_eq!(calls[2]["function"]["arguments"].as_str(), Some(" && pwd"));
}

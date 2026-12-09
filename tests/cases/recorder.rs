use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, RwLock};
use std::thread;

use agent_cassette::common::contracts::protocol::{
    ChatMessage, LlmRequest, ToolCall, ToolFunction,
};
use agent_cassette::common::contracts::request::NormalizedRequest;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
use agent_cassette::gateway::router::{BackendContext, LlmBackend, ShapeOverrides};
use agent_cassette::recorder::actrail::ActrailConfig;
use agent_cassette::recorder::create_recorder;
use agent_cassette::recorder::session::config::SessionConfig;
use agent_cassette::recorder::session::{ChunkRecord, Trajectory};
use agent_cassette::recorder::trim::config::TrimConfig;
use agent_cassette::recorder::{RecorderConfig, SessionRecording};
use agent_cassette::replay::create_replay;
use agent_cassette::script_store::{
    create_store, ScriptStore, ScriptStoreConfig, ScriptUpdateSink,
};
use agent_cassette::telemetry::start_telemetry;
use futures::StreamExt;

use crate::common::*;

async fn replay_text(backend: &Arc<dyn LlmBackend>, ctx: BackendContext, content: &str) -> String {
    let req = LlmRequest {
        model: "GLM-5.2".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: Some(content.to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let stream = backend
        .stream(ctx, req, serde_json::json!({}))
        .await
        .unwrap();
    let mut texts = String::new();
    let mut events = stream.events;
    while let Some(ev) = events.next().await {
        if let Ok(sse) = ev {
            texts.push_str(&sse.data);
        }
    }
    texts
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
        work.join("control-state.json").to_str().unwrap(),
    ));

    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(&cfg.recorder, store.clone(), sink, group_stores, sinks)
        .unwrap()
        .recording();

    let traj = Trajectory {
        started_at_us: None,
        session_id: "rec-session-1".to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "hello recorded".to_string(),
            has_tools: false,
        },
        chunks: vec![
            ChunkRecord {
                raw: None,
                delta: "A".to_string(),
                ts_ms: 10,
                tool_calls: vec![],
            },
            ChunkRecord {
                raw: None,
                delta: "B".to_string(),
                ts_ms: 30,
                tool_calls: vec![],
            },
        ],
        ttft_ms: 10,
        tpot_ms: Some(20.0),
        prompt_tokens: None,
        cached_tokens: None,
        output_tokens: Some(2),
        output_duration_us: Some(20_000),
        total_duration_us: None,
        finish_reason: Some("stop".to_string()),
        hook_operation: None,
        request_raw: None,
    };

    let first = recorder.record_trajectory(traj.clone()).await.unwrap();
    assert_eq!(first.meta.version, 1);
    let second = recorder.record_trajectory(traj).await.unwrap();
    // 就地更新：同 id 剧本保持版本不变（节点同键替换）
    assert_eq!(second.meta.version, 1);

    let loaded = store.get_script(&first.meta.id, None).unwrap();
    assert_eq!(loaded.meta.version, 1);
    assert_eq!(loaded.nodes.len(), 1);
    assert_eq!(loaded.nodes[0].response.chunks.len(), 2);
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
        work.join("control-state.json").to_str().unwrap(),
    ));
    let store = create_store(&cfg.script_store).unwrap();
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let group_stores = Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(
        &cfg.recorder,
        store.clone(),
        telemetry.sink(),
        group_stores.clone(),
        Arc::new(RwLock::new(HashMap::new())),
    )
    .unwrap();
    let control = create_script_control(
        &ScriptControlConfig {},
        store.clone(),
        group_stores,
        recorder.hook_plan_admin(),
    );

    let v1 = control.import_script(sample_script()).unwrap();
    assert_eq!(v1.meta.version, 1);

    let openai_json = control.export_script("s1", "openai").unwrap();
    let anthropic_json = control.export_script("s1", "anthropic").unwrap();
    assert_eq!(anthropic_json["provider"].as_str(), Some("anthropic"));
    assert_eq!(anthropic_json["format_version"].as_u64(), Some(2));
    assert!(anthropic_json.get("messages").is_none());
    assert_eq!(openai_json["provider"].as_str(), Some("openai"));
    assert_eq!(openai_json["format_version"].as_u64(), Some(2));
    assert!(openai_json.get("request").is_none());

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
async fn group_recording_syncs_to_global() {
    let work = temp_dir("groupsync");
    let global_root = work.join("global");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let cfg = parse_config(&base_toml(
        port,
        global_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let global = create_store(&cfg.script_store).unwrap();
    let group_root = work.join("group");
    let group_store = create_store(&ScriptStoreConfig { root: group_root }).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    group_stores
        .write()
        .unwrap()
        .insert("g1".to_string(), group_store.clone());
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(&cfg.recorder, global.clone(), sink, group_stores, sinks)
        .unwrap()
        .recording();

    let traj = Trajectory {
        started_at_us: None,
        session_id: "rec-group-session".to_string(),
        group: "g1".to_string(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "hello group".to_string(),
            has_tools: false,
        },
        chunks: vec![ChunkRecord {
            raw: None,
            delta: "A".to_string(),
            ts_ms: 10,
            tool_calls: vec![],
        }],
        ttft_ms: 10,
        tpot_ms: Some(20.0),
        prompt_tokens: None,
        cached_tokens: None,
        output_tokens: Some(1),
        output_duration_us: Some(0),
        total_duration_us: None,
        finish_reason: Some("stop".to_string()),
        hook_operation: None,
        request_raw: None,
    };

    recorder.record_trajectory(traj.clone()).await.unwrap();
    assert_eq!(global.list_meta().unwrap().len(), 1);
    assert_eq!(group_store.list_meta().unwrap().len(), 1);

    recorder.record_trajectory(traj).await.unwrap();
    assert_eq!(
        global
            .get_script("rec-group-session", None)
            .unwrap()
            .meta
            .version,
        1,
        "同 id 就地更新不递增版本"
    );
    assert_eq!(
        group_store
            .get_script("rec-group-session", None)
            .unwrap()
            .meta
            .version,
        1,
        "组目录就地更新不递增版本"
    );
}

#[tokio::test]
async fn session_script_appends_nodes_live() {
    let work = temp_dir("sessionappend");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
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
        group_stores,
        sinks.clone(),
    )
    .unwrap()
    .recording();
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        ..RuntimePolicy::default()
    }));
    let replay = create_replay(&cfg.replay, store.clone(), policy, sink).unwrap();
    sinks
        .write()
        .unwrap()
        .insert("default".to_string(), replay.clone());

    let traj = |content: &str, delta: &str| Trajectory {
        started_at_us: None,
        session_id: "s1".to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: content.to_string(),
            has_tools: false,
        },
        chunks: vec![ChunkRecord {
            raw: None,
            delta: delta.to_string(),
            ts_ms: 10,
            tool_calls: vec![],
        }],
        ttft_ms: 10,
        tpot_ms: Some(20.0),
        prompt_tokens: None,
        cached_tokens: None,
        output_tokens: Some(1),
        output_duration_us: Some(0),
        total_duration_us: None,
        finish_reason: Some("stop".to_string()),
        hook_operation: None,
        request_raw: None,
    };

    let replay_backend: Arc<dyn LlmBackend> = replay;
    let ctx = |session: &str| BackendContext {
        session_id: session.to_string(),
        request_id: "r1".to_string(),
        shape: ShapeOverrides::default(),
        group: String::new(),
        force_recording: false,
        force_probe: false,
        received_us: 0,
        replay_lock: None,
        client_ip: None,
    };

    // 先在空仓库上建立热索引，再录入首个剧本；下一次回放必须能访问首个节点。
    let empty_request = LlmRequest {
        model: "GLM-5.2".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: Some("alpha".to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        replay_backend
            .stream(ctx("empty"), empty_request, serde_json::json!({}))
            .await
            .is_err(),
        "录制前的空索引不应命中"
    );

    // 第一次录制（node1）标脏后，下次访问应刷新空索引。
    recorder
        .record_trajectory(traj("alpha", "A"))
        .await
        .unwrap();
    let text = replay_text(&replay_backend, ctx("s1"), "alpha").await;
    assert!(text.contains("A"), "首次回放应命中 node1: {text}");

    // 同 session 追加 node2：下次回放按需刷新索引
    recorder.record_trajectory(traj("beta", "B")).await.unwrap();
    let loaded = store.get_script("s1", None).unwrap();
    assert_eq!(loaded.meta.version, 1);
    assert_eq!(loaded.nodes.len(), 2, "同 session 应追加节点而非新版本");
    let text = replay_text(&replay_backend, ctx("s1"), "beta").await;
    assert!(text.contains("B"), "追加节点后应立即回放命中: {text}");
    let text = replay_text(&replay_backend, ctx("s1"), "alpha").await;
    assert!(text.contains("A"), "原节点仍可回放: {text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_same_session_record_keeps_all_nodes() {
    let work = temp_dir("concurrent-record");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder: Arc<dyn SessionRecording> =
        create_recorder(&cfg.recorder, store.clone(), sink, group_stores, sinks)
            .unwrap()
            .recording();

    let tasks: Vec<_> = (0..20)
        .map(|i| {
            let recorder = recorder.clone();
            let traj = Trajectory {
                started_at_us: None,
                session_id: "s1".to_string(),
                group: String::new(),
                provider: "dashscope".to_string(),
                model: "GLM-5.2".to_string(),
                request: NormalizedRequest {
                    model: "GLM-5.2".to_string(),
                    role_seq: vec!["user".to_string()],
                    content_sig: format!("content-{i}"),
                    has_tools: false,
                },
                chunks: vec![ChunkRecord {
                    raw: None,
                    delta: format!("D{i}"),
                    ts_ms: 10,
                    tool_calls: vec![],
                }],
                ttft_ms: 10,
                tpot_ms: Some(20.0),
                prompt_tokens: None,
                cached_tokens: None,
                output_tokens: Some(1),
                output_duration_us: Some(0),
                total_duration_us: None,
                finish_reason: Some("stop".to_string()),
                hook_operation: None,
                request_raw: None,
            };
            tokio::spawn(async move {
                recorder.record_trajectory(traj).await.unwrap();
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }

    let script = store.get_script("s1", None).unwrap();
    assert_eq!(script.meta.version, 1);
    assert_eq!(
        script.nodes.len(),
        20,
        "同 session 并发录制不应丢节点（仓库合并事务）"
    );
}

/// 工具调用按片段录制（续片段 id/name 为空）后，allow 列表剪切必须保留
/// allowed 工具的续片段，否则 arguments 再次丢失（与首片段同 bug）。
#[tokio::test]
async fn tool_trim_keeps_continuation_fragments_of_allowed_calls() {
    let work = temp_dir("tooltrim");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
    let recorder_cfg = RecorderConfig {
        trim: TrimConfig {
            allow_tools: vec!["bash".to_string()],
        },
        ..Default::default()
    };
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(&recorder_cfg, store.clone(), sink, group_stores, sinks)
        .unwrap()
        .recording();

    let traj = Trajectory {
        started_at_us: None,
        session_id: "rec-trim-session".to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "trim me".to_string(),
            has_tools: true,
        },
        chunks: vec![
            ChunkRecord {
                raw: None,
                delta: String::new(),
                ts_ms: 10,
                tool_calls: vec![
                    ToolCall {
                        id: "call_bash".to_string(),
                        function: ToolFunction {
                            name: "bash".to_string(),
                            arguments: String::new(),
                        },
                    },
                    ToolCall {
                        id: "call_py".to_string(),
                        function: ToolFunction {
                            name: "python".to_string(),
                            arguments: String::new(),
                        },
                    },
                ],
            },
            ChunkRecord {
                raw: None,
                delta: String::new(),
                ts_ms: 20,
                tool_calls: vec![
                    ToolCall {
                        id: String::new(),
                        function: ToolFunction {
                            name: String::new(),
                            arguments: "ls -la".to_string(),
                        },
                    },
                    ToolCall {
                        id: String::new(),
                        function: ToolFunction {
                            name: String::new(),
                            arguments: "print(1)".to_string(),
                        },
                    },
                ],
            },
            ChunkRecord {
                raw: None,
                delta: String::new(),
                ts_ms: 30,
                tool_calls: vec![ToolCall {
                    id: String::new(),
                    function: ToolFunction {
                        name: String::new(),
                        arguments: " && pwd".to_string(),
                    },
                }],
            },
        ],
        ttft_ms: 10,
        tpot_ms: Some(10.0),
        prompt_tokens: None,
        cached_tokens: None,
        output_tokens: Some(3),
        output_duration_us: Some(20_000),
        total_duration_us: None,
        finish_reason: Some("tool_calls".to_string()),
        hook_operation: None,
        request_raw: None,
    };

    recorder.record_trajectory(traj).await.unwrap();
    let script = store.get_script("rec-trim-session", None).unwrap();
    let chunks = &script.nodes[0].response.chunks;
    assert_eq!(chunks.len(), 3);
    // python 整条调用（含续片段）被剪除；bash 首片段与续片段全部保留
    assert_eq!(chunks[0].tool_calls.len(), 1, "python 首片段应被剪除");
    assert_eq!(chunks[0].tool_calls[0].id, "call_bash");
    assert_eq!(chunks[0].tool_calls[0].function.name, "bash");
    assert_eq!(chunks[1].tool_calls.len(), 1, "python 续片段不应残留");
    assert_eq!(chunks[1].tool_calls[0].function.arguments, "ls -la");
    assert_eq!(chunks[2].tool_calls.len(), 1);
    assert_eq!(chunks[2].tool_calls[0].function.arguments, " && pwd");
}

/// request_raw 默认不保留；开启 `recorder.session.retain_request_raw` 后才写入 meta。
#[tokio::test]
async fn request_raw_retention_is_opt_in() {
    async fn record_once(retain: bool) -> Option<LlmRequest> {
        let work = temp_dir(if retain { "retain-on" } else { "retain-off" });
        let scripts = work.join("scripts");
        let telemetry_path = work.join("telemetry.ndjson");
        let cfg = parse_config(&base_toml(
            free_port(),
            scripts.to_str().unwrap(),
            telemetry_path.to_str().unwrap(),
            "direct",
            work.join("control-state.json").to_str().unwrap(),
        ));
        let recorder_cfg = RecorderConfig {
            session: SessionConfig {
                retain_request_raw: retain,
            },
            ..cfg.recorder.clone()
        };
        let telemetry = start_telemetry(&cfg.telemetry).unwrap();
        let sink = telemetry.sink();
        let store = create_store(&cfg.script_store).unwrap();
        let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let recorder = create_recorder(&recorder_cfg, store.clone(), sink, group_stores, sinks)
            .unwrap()
            .recording();
        let raw = LlmRequest {
            model: "GLM-5.2".to_string(),
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: Some("hello".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        };
        recorder
            .record_trajectory(Trajectory {
                started_at_us: None,
                session_id: "retain-session".to_string(),
                group: String::new(),
                provider: "dashscope".to_string(),
                model: "GLM-5.2".to_string(),
                request: NormalizedRequest {
                    model: "GLM-5.2".to_string(),
                    role_seq: vec!["user".to_string()],
                    content_sig: "hello".to_string(),
                    has_tools: false,
                },
                chunks: vec![ChunkRecord {
                    raw: None,
                    delta: "hi".to_string(),
                    ts_ms: 10,
                    tool_calls: vec![],
                }],
                ttft_ms: 10,
                tpot_ms: None,
                prompt_tokens: None,
                cached_tokens: None,
                output_tokens: Some(1),
                output_duration_us: Some(0),
                total_duration_us: None,
                finish_reason: Some("stop".to_string()),
                hook_operation: None,
                request_raw: Some(raw.clone()),
            })
            .await
            .unwrap();
        store
            .get_script("retain-session", None)
            .unwrap()
            .request_raw
    }

    assert!(record_once(false).await.is_none());
    assert!(record_once(true).await.is_some());
}

/// recorder.actrail.session_source=recorder 时，直推请求应携带 X-Actrail-Session-Key。
#[tokio::test]
async fn actrail_export_forwards_recorder_session_header() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub receiver");
    let addr = listener.local_addr().expect("stub address");
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept export request");
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut chunk).expect("read request headers");
            if read == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..read]);
        }
        let headers = String::from_utf8_lossy(&buf).into_owned();
        let _ = stream.write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n");
        headers
    });

    let work = temp_dir("actrail-session");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
    let recorder_cfg = RecorderConfig {
        session: SessionConfig {
            retain_request_raw: true,
        },
        actrail: ActrailConfig {
            enabled: true,
            receiver_url: format!("http://{addr}"),
            endpoint_key: "primary".to_string(),
            session_source: "recorder".to_string(),
            ..Default::default()
        },
        ..cfg.recorder.clone()
    };
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(&recorder_cfg, store.clone(), sink, group_stores, sinks)
        .unwrap()
        .recording();
    let raw = LlmRequest {
        model: "GLM-5.2".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: Some("hello".to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    recorder
        .record_trajectory(Trajectory {
            started_at_us: None,
            session_id: "client-session-9".to_string(),
            group: String::new(),
            provider: "dashscope".to_string(),
            model: "GLM-5.2".to_string(),
            request: NormalizedRequest {
                model: "GLM-5.2".to_string(),
                role_seq: vec!["user".to_string()],
                content_sig: "hello".to_string(),
                has_tools: false,
            },
            chunks: vec![ChunkRecord {
                raw: None,
                delta: "hi".to_string(),
                ts_ms: 10,
                tool_calls: vec![],
            }],
            ttft_ms: 10,
            tpot_ms: None,
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(0),
            total_duration_us: None,
            finish_reason: Some("stop".to_string()),
            hook_operation: None,
            request_raw: Some(raw),
        })
        .await
        .unwrap();

    // 让导出的异步 POST 有机会发出，再回收接收线程。
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let headers = handle.join().expect("stub receiver finished");
    let lower = headers.to_lowercase();
    assert!(
        lower.contains("x-actrail-session-key: client-session-9"),
        "headers={headers}"
    );
}

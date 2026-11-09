//! 磁带负载画像 e2e：录制字段落盘、AcTrail 原生捕获（真实 actrailweb HTTP
//! 服务 + 真实 actraild trace fixture）、旧版 sidecar 兼容、偏好开关。
//!
//! fixtures/actrail-smoke*.json 捕获自 colima 内运行中的真实 actraild
//! （trace-1，actrail-smoke，root + 4 个非根 exec 进程，跨度 53ms）。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::profile::ToolSidecar;
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
use agent_cassette::recorder::create_recorder;
use agent_cassette::script_store::{create_store, ScriptStore, ScriptUpdateSink};
use axum::response::IntoResponse;

use crate::common::{
    base_toml, free_port, parse_config, start_gateway, start_gateway_with_actrail, temp_dir,
};

const FIXTURE_DETAIL: &str = include_str!("../fixtures/actrail-smoke.json");
const FIXTURE_LIST: &str = include_str!("../fixtures/actrail-smoke-list.json");
const LIVEQA_DETAIL: &str = include_str!("../fixtures/live-qa-1.json");
const LIVEQA_LIST: &str = include_str!("../fixtures/live-qa-1-list.json");

fn fixture_trace_t0_us() -> u64 {
    fixture_trace_t0(FIXTURE_DETAIL)
}

fn fixture_trace_t0(detail: &str) -> u64 {
    let detail: serde_json::Value = serde_json::from_str(detail).unwrap();
    detail["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["lane"] == "process")
        .map(|row| row["observed_at"].as_u64().unwrap_or(0))
        .min()
        .unwrap()
        * 1000
}

fn fixture_trace_started_at_us(detail: &str) -> u64 {
    let detail: serde_json::Value = serde_json::from_str(detail).unwrap();
    detail["trace"]["started_at"].as_u64().unwrap_or(0) * 1000
}

fn timed_script(session_id: &str, arrivals_ms: &[u64]) -> Script {
    timed_script_at(session_id, arrivals_ms, fixture_trace_t0_us())
}

fn timed_script_at(session_id: &str, arrivals_ms: &[u64], t0_us: u64) -> Script {
    let nodes: Vec<ScriptNode> = arrivals_ms
        .iter()
        .map(|&offset_ms| ScriptNode {
            match_key: MatchKey::Prefix(format!("turn-{offset_ms}")),
            response: RecordedResponseData {
                chunks: vec![RecordedChunk {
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
                finish_reason: Some("stop".to_string()),
                started_at_us: Some(t0_us + offset_ms * 1000),
                total_duration_us: Some(8_000),
            },
            hook: None,
            weight: 1.0,
        })
        .collect();
    Script {
        meta: ScriptMeta {
            id: session_id.to_string(),
            name: session_id.to_string(),
            version: 1,
            created_at_us: 1,
            node_count: nodes.len(),
            source_session: Some(session_id.to_string()),
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes,
        request_raw: None,
    }
}

/// 真实 HTTP 服务回放 actrailweb REST 响应（字节来自运行中的 actraild）。
async fn start_actrailweb_fixture() -> String {
    start_actrailweb_fixture_for("actrail-smoke", FIXTURE_LIST, FIXTURE_DETAIL).await
}

/// 真实 HTTP 服务回放 actrailweb REST 响应（字节来自运行中的 actraild）。
/// trace-1 与 trace-27 各挂一条详情路由。
async fn start_actrailweb_fixture_for(
    trace_name: &str,
    list_body: &'static str,
    _detail_body: &'static str,
) -> String {
    let trace_name = trace_name.to_string();
    let list_handler =
        move |axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>| {
            let trace_name = trace_name.clone();
            async move {
                let body = if params.get("name").map(String::as_str) == Some(&trace_name) {
                    serde_json::from_str::<serde_json::Value>(list_body).unwrap()
                } else {
                    serde_json::json!({ "traces": [] })
                };
                (axum::http::StatusCode::OK, axum::Json(body))
            }
        };
    let detail_handler = |axum::extract::Path(id): axum::extract::Path<String>| async move {
        match id.as_str() {
            "1" => serve_trace_fixture(&id, "1", FIXTURE_DETAIL).await,
            "27" => serve_trace_fixture(&id, "27", LIVEQA_DETAIL).await,
            _ => (
                axum::http::StatusCode::NOT_FOUND,
                axum::Json(serde_json::json!({ "error": format!("trace {id} not found") })),
            )
                .into_response(),
        }
    };
    let app = axum::Router::new()
        .route("/api/traces", axum::routing::get(list_handler))
        .route("/api/traces/{id}", axum::routing::get(detail_handler));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn serve_trace_fixture(
    id: &str,
    expected: &str,
    body: &'static str,
) -> axum::response::Response {
    if id == expected {
        (
            axum::http::StatusCode::OK,
            axum::Json(serde_json::from_str::<serde_json::Value>(body).unwrap()),
        )
            .into_response()
    } else {
        (
            axum::http::StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": format!("trace {id} not found") })),
        )
            .into_response()
    }
}

/// 真实 trace-27（live-qa-1）：process lane 时间戳整体漂移 8.6h（VM 挂起后
/// boottime 偏移），trace header 时钟正确——捕获必须以 header 为锚重定基，
/// 会话窗口不被漂移时钟拉长，磁带 LLM 片与 tool 片落在同一时间轴上。
#[tokio::test]
async fn process_clock_drift_is_rebased_onto_trace_header_window() {
    let actrail_api = start_actrailweb_fixture_for("live-qa-1", LIVEQA_LIST, LIVEQA_DETAIL).await;
    let work = temp_dir("profile-drift");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let liveqa_t0 = fixture_trace_started_at_us(LIVEQA_DETAIL);
    let base = start_gateway_with_actrail(
        &scripts_root,
        &telemetry_path,
        free_port(),
        vec![timed_script_at("live-qa-1", &[2500, 5000], liveqa_t0)],
        &actrail_api,
    )
    .await;

    let client = reqwest::Client::new();
    let capture = client
        .post(format!("{base}/internal/scripts/live-qa-1/actrail-capture"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(capture.status(), reqwest::StatusCode::OK);

    let profile: serde_json::Value = client
        .get(format!("{base}/internal/scripts/live-qa-1/profile"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let timeline = &profile["timeline"];
    let span_us = timeline["session_span_us"].as_u64().unwrap();
    // 真实 bash 树 7.2s；被漂移时钟污染会变成 ~8.6h。
    assert!(
        span_us > 5_000_000 && span_us < 10_000_000,
        "session span {span_us} polluted by drifted process clock"
    );
    let root = timeline["agent_spans"]
        .as_array()
        .unwrap()
        .iter()
        .find(|span| span["kind"] == "root")
        .expect("root span");
    assert!(root["end_us"].as_u64().unwrap() <= span_us + 1000);
    // 磁带 LLM 片（header 时钟 +2.5s / +5.0s）必须与 rebased tool 片同轴。
    let llm_start = timeline["llm_spans"][0]["start_us"].as_u64().unwrap();
    assert!(
        llm_start > 2_000_000 && llm_start < 3_000_000,
        "llm span misplaced: {llm_start}"
    );
    // 非根 exec 进程：3 sleep + ls + uname，时长不受重定基影响。
    let tool_spans = timeline["tool_spans"].as_array().unwrap();
    assert_eq!(tool_spans.len(), 5);
    assert_eq!(
        tool_spans
            .iter()
            .filter(|span| span["tool_type"] == "sleep")
            .count(),
        3
    );
    assert!(tool_spans.iter().all(|span| {
        let end = span["end_us"].as_u64().unwrap();
        let start = span["start_us"].as_u64().unwrap();
        end > start && end <= span_us + 1000
    }));
}

/// 导出信封携带行为 sidecar（tool_profile），导入后完整还原——
/// 磁带单 JSON = 自包含任务资产（LLM 轨迹 + 行为轨迹）。
#[tokio::test]
async fn sidecar_travels_through_export_import() {
    let work = temp_dir("profile-portability");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts_root,
        &telemetry_path,
        free_port(),
        "direct",
        vec![timed_script("portable-session", &[10])],
    )
    .await;
    let client = reqwest::Client::new();

    let sidecar = serde_json::json!({
        "mode": "record",
        "trace_id": "trace-portable",
        "captured_at_us": 42,
        "t0_us": 1793277000000000u64,
        "session_span_us": 30_000,
        "llm_spans": [{ "start_us": 10_000, "end_us": 18_000 }],
        "tool_spans": [{ "label": "/usr/bin/git", "tool_type": "git", "start_us": 20_000, "end_us": 25_000, "duration_ms": 5.0 }],
        "agent_spans": [{ "kind": "root", "start_us": 0, "end_us": 30_000 }]
    });
    let put = client
        .put(format!(
            "{base}/internal/scripts/portable-session/tool-profile"
        ))
        .json(&sidecar)
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    let export: serde_json::Value = client
        .get(format!("{base}/internal/scripts/portable-session/export"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        export["tool_profile"].is_object(),
        "export envelope missing tool_profile: {export}"
    );

    let mut import_body = export;
    import_body["script"]["meta"]["id"] = serde_json::json!("imported-portable");
    let created = client
        .post(format!("{base}/internal/scripts"))
        .json(&import_body)
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), reqwest::StatusCode::CREATED);

    let profile: serde_json::Value = client
        .get(format!("{base}/internal/scripts/imported-portable/profile"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(profile["tool"]["spans_count"], 1, "sidecar lost on import");
    assert_eq!(
        profile["timeline"]["tool_spans"][0]["tool_type"], "git",
        "tool span missing after roundtrip"
    );
    assert_eq!(
        profile["timeline"]["llm_spans"].as_array().unwrap().len(),
        1,
        "llm spans lost on import"
    );
}

/// 画像归因分类：agent 宿主进程的全程包络片（如 opencode）与 LLM 等待
/// 期间的后台执行（如文件监控触发的 git）不得计入 tool 维度——真实
/// 工具只在 LLM 轮间隙执行；被剔除的框架内部行为单独计数。
#[tokio::test]
async fn profile_reclassifies_root_and_framework_spans() {
    let work = temp_dir("profile-reclass");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts_root,
        &telemetry_path,
        free_port(),
        "direct",
        vec![timed_script("reclass-session", &[50, 200])],
    )
    .await;
    let client = reqwest::Client::new();

    let sidecar = serde_json::json!({
        "mode": "record",
        "trace_id": "trace-reclass",
        "captured_at_us": 42,
        "t0_us": 1_793_090_000_000_000u64,
        "session_span_us": 400_000,
        "llm_spans": [
            { "start_us": 50_000, "end_us": 150_000 },
            { "start_us": 200_000, "end_us": 300_000 }
        ],
        "agent_spans": [{ "kind": "root", "start_us": 0, "end_us": 400_000 }],
        "tool_spans": [
            { "label": "/usr/local/bin/opencode", "tool_type": "opencode", "start_us": 0, "end_us": 398_000 },
            { "label": "/usr/bin/git", "tool_type": "git", "start_us": 60_000, "end_us": 61_000 },
            { "label": "/usr/bin/git", "tool_type": "git", "start_us": 250_000, "end_us": 251_000 },
            { "label": "/bin/bash", "tool_type": "bash", "start_us": 160_000, "end_us": 190_000 },
            { "label": "/usr/bin/python3", "tool_type": "python3", "start_us": 310_000, "end_us": 330_000 }
        ]
    });
    let put = client
        .put(format!(
            "{base}/internal/scripts/reclass-session/tool-profile"
        ))
        .json(&sidecar)
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    let profile: serde_json::Value = client
        .get(format!("{base}/internal/scripts/reclass-session/profile"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tool_spans = profile["timeline"]["tool_spans"].as_array().unwrap();
    assert_eq!(tool_spans.len(), 2, "only real tool spans in the lane");
    let labels: Vec<&str> = tool_spans
        .iter()
        .map(|span| span["label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"/bin/bash"), "labels: {labels:?}");
    assert!(labels.contains(&"/usr/bin/python3"), "labels: {labels:?}");
    assert_eq!(
        profile["tool"]["spans_count"], 2,
        "tool dim counts real spans"
    );
    assert_eq!(profile["tool"]["framework"]["spans_count"], 2);
    assert_eq!(profile["tool"]["total_duration_ms"], 50.0);
    let by_type = profile["tool"]["by_type"].as_array().unwrap();
    assert_eq!(by_type.len(), 2, "framework/root excluded from type mix");
    assert_eq!(
        profile["attribution"]["tool_us"], 50_000,
        "attribution counts real tools only"
    );
    assert_eq!(profile["attribution"]["llm_us"], 200_000);
    let agent_spans = profile["timeline"]["agent_spans"].as_array().unwrap();
    assert!(
        agent_spans.iter().any(|span| span["kind"] == "root"
            && span["start_us"] == 0
            && span["end_us"] == 400_000),
        "root envelope stays on the agent lane: {agent_spans:?}"
    );
}

/// 录制路径必须把绝对到达时刻与总耗时落进磁带节点（画像时间轴的数据源）。
#[tokio::test]
async fn record_persists_node_absolute_timing() {
    let work = temp_dir("profile-record");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
        work.join("control-state.json").to_str().unwrap(),
    ));
    let telemetry = agent_cassette::telemetry::start_telemetry(&cfg.telemetry).unwrap();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(
        &cfg.recorder,
        store.clone(),
        telemetry.sink(),
        group_stores,
        sinks,
    )
    .unwrap()
    .recording();

    recorder
        .record_trajectory(crate::common::sample_trajectory(
            "profile-timing-session",
            Some(1_793_087_000_000),
        ))
        .await
        .unwrap();

    let script = store.get_script("profile-timing-session", None).unwrap();
    assert_eq!(
        script.nodes[0].response.started_at_us,
        Some(1_793_087_000_000)
    );
    assert_eq!(script.nodes[0].response.total_duration_us, Some(20_000));
}

/// 原生捕获：网关经 actrailweb REST 拉取真实 trace，归档 sidecar，画像
/// 呈现 agent / tool / LLM 三泳道与 tool 种类统计。
#[tokio::test]
async fn actrail_capture_builds_three_lane_profile() {
    let actrail_api = start_actrailweb_fixture().await;
    let work = temp_dir("profile-capture");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway_with_actrail(
        &scripts_root,
        &telemetry_path,
        free_port(),
        vec![timed_script("actrail-smoke", &[5, 20])],
        &actrail_api,
    )
    .await;

    let client = reqwest::Client::new();
    let capture = client
        .post(format!(
            "{base}/internal/scripts/actrail-smoke/actrail-capture"
        ))
        .json(&serde_json::json!({ "trace_name": "actrail-smoke" }))
        .send()
        .await
        .unwrap();
    let capture_status = capture.status();
    let capture_body = capture.text().await.unwrap_or_default();
    assert_eq!(capture_status, reqwest::StatusCode::OK, "{capture_body}");
    let summary: serde_json::Value = serde_json::from_str(&capture_body).unwrap();
    assert_eq!(summary["trace_id"], "trace-1");
    assert_eq!(summary["llm_spans"], 2);
    // 真实 trace：root 之外 4 个 exec 进程（locale-check / locale / mesg / ls）。
    assert_eq!(summary["tool_spans"], 4);

    let sidecars: serde_json::Value = client
        .get(format!(
            "{base}/internal/scripts/actrail-smoke/tool-profile"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!sidecars["profile"].is_null(), "sidecar archived");

    let profile: serde_json::Value = client
        .get(format!("{base}/internal/scripts/actrail-smoke/profile"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let timeline = &profile["timeline"];
    assert_eq!(timeline["llm_spans"].as_array().unwrap().len(), 2);
    // 真实 trace 中 locale（25-32ms）完全落在第二个 LLM 请求区间
    //（25-33ms）内：agent 阻塞等待期间的并发执行归框架内部行为，
    // 不进 tool 泳道，单独计入 framework 统计。
    let tool_spans = timeline["tool_spans"].as_array().unwrap();
    assert_eq!(tool_spans.len(), 3);
    let types: std::collections::HashSet<&str> = tool_spans
        .iter()
        .map(|span| span["tool_type"].as_str().unwrap())
        .collect();
    for expected in ["locale-check", "mesg", "ls"] {
        assert!(
            types.contains(expected),
            "missing type {expected}: {types:?}"
        );
    }
    assert!(tool_spans
        .iter()
        .all(|span| span["end_us"].as_u64().unwrap() > span["start_us"].as_u64().unwrap()));

    let agent_spans = timeline["agent_spans"].as_array().unwrap();
    assert!(
        agent_spans.iter().any(|span| span["kind"] == "root"
            && span["end_us"].as_u64().unwrap() > span["start_us"].as_u64().unwrap()),
        "agent root span missing: {agent_spans:?}"
    );
    assert!(
        agent_spans.iter().any(|span| span["kind"] == "processing"),
        "agent processing residual missing: {agent_spans:?}"
    );
    // 阻塞等待不落盘：agent 泳道只有 root/processing，无 blocked 状态片。
    assert!(
        agent_spans
            .iter()
            .all(|span| span["kind"] == "root" || span["kind"] == "processing"),
        "unexpected agent span kinds: {agent_spans:?}"
    );

    let tool_dim = &profile["tool"];
    let by_type = tool_dim["by_type"].as_array().unwrap();
    assert_eq!(by_type.len(), 3);
    assert!(by_type.iter().all(|entry| entry["count"] == 1));
    assert_eq!(tool_dim["spans_count"], 3);
    assert_eq!(tool_dim["framework"]["spans_count"], 1);
    let share_sum: f64 = by_type
        .iter()
        .map(|entry| entry["share"].as_f64().unwrap())
        .sum();
    assert!((share_sum - 1.0).abs() < 1e-9, "share sum {share_sum}");

    let attribution = &profile["attribution"];
    assert!(attribution["llm_us"].as_u64().unwrap() > 0);
    assert!(attribution["tool_us"].as_u64().unwrap() > 0);
    assert!(attribution["agent_processing_us"].as_u64().unwrap() > 0);
    assert_eq!(
        attribution["session_span_us"],
        timeline["session_span_us"].as_u64().unwrap()
    );

    assert!(profile["session"]["span_us"].as_u64().is_some());
    assert_eq!(profile["llm"]["rounds"].as_array().unwrap().len(), 2);
    assert_eq!(profile["llm"]["quantiles"]["ttft_ms"]["p50"], 5.0);
}

/// 旧版 sidecar（无 agent_spans / tool_type）经 PUT 归档仍可解析：
/// tool_type 缺省 other，agent 泳道为空，其余维度正常。
#[tokio::test]
async fn legacy_sidecar_put_still_merges_into_profile() {
    let work = temp_dir("profile-legacy");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts_root,
        &telemetry_path,
        free_port(),
        "direct",
        vec![timed_script("legacy-session", &[10])],
    )
    .await;

    let legacy = serde_json::json!({
        "mode": "record",
        "trace_id": "trace-legacy",
        "captured_at_us": 42,
        "t0_us": 1793087242830000u64,
        "session_span_us": 40_000,
        "llm_spans": [{ "start_us": 5_000, "end_us": 15_000 }],
        "tool_spans": [{ "label": "/usr/bin/bash", "start_us": 20_000, "end_us": 30_000, "duration_ms": 10.0 }]
    });
    let client = reqwest::Client::new();
    let put = client
        .put(format!(
            "{base}/internal/scripts/legacy-session/tool-profile"
        ))
        .json(&legacy)
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    let profile: serde_json::Value = client
        .get(format!("{base}/internal/scripts/legacy-session/profile"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        profile["tool"]["by_type"][0]["tool_type"], "other",
        "legacy span defaults to other type"
    );
    assert_eq!(
        profile["timeline"]["agent_spans"].as_array().unwrap().len(),
        0
    );
    assert_eq!(
        profile["timeline"]["tool_spans"].as_array().unwrap().len(),
        1
    );
    assert_eq!(profile["tool"]["spans_count"], 1);
}

/// 偏好开关端点：默认关，PUT 热更新后读回一致。
#[tokio::test]
async fn actrail_preference_roundtrip() {
    let work = temp_dir("profile-pref");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts_root,
        &telemetry_path,
        free_port(),
        "direct",
        vec![],
    )
    .await;

    let client = reqwest::Client::new();
    let initial: serde_json::Value = client
        .get(format!("{base}/internal/actrail-preference"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(initial["enabled"], false);

    let put = client
        .put(format!("{base}/internal/actrail-preference"))
        .json(&serde_json::json!({ "enabled": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    let updated: serde_json::Value = client
        .get(format!("{base}/internal/actrail-preference"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated["enabled"], true);
}

/// 未配置 actrailweb 地址时，捕获端点必须明确报 412 而不是静默失败。
#[tokio::test]
async fn actrail_capture_rejects_when_unconfigured() {
    let work = temp_dir("profile-unconfigured");
    let scripts_root = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts_root,
        &telemetry_path,
        free_port(),
        "direct",
        vec![timed_script("unconfigured-session", &[5])],
    )
    .await;

    let client = reqwest::Client::new();
    let capture = client
        .post(format!(
            "{base}/internal/scripts/unconfigured-session/actrail-capture"
        ))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(capture.status(), reqwest::StatusCode::PRECONDITION_FAILED);
}

/// ToolSidecar 契约：老 JSON（仅 mode）可无损解析，字段默认值符合约定。
#[test]
fn sidecar_contract_tolerates_minimal_payload() {
    let sidecar: ToolSidecar =
        serde_json::from_str(r#"{ "mode": "record" }"#).expect("parse minimal sidecar");
    assert_eq!(sidecar.mode, "record");
    assert!(sidecar.llm_spans.is_empty());
    assert!(sidecar.tool_spans.is_empty());
    assert!(sidecar.agent_spans.is_empty());
}

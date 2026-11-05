//! 剧本查看/编辑与一致性校验（UC-19）：container 级真实 e2e（缺字段 / 损毁禁止修改）。

use agent_cassette::common::contracts::request::NormalizedRequest;
use agent_cassette::recorder::{ChunkRecord, ScriptBuilder, Trajectory};
use agent_cassette::script_store::{create_store, ScriptStoreConfig};

use std::io::Write;

use crate::common::*;

async fn view_script(client: &reqwest::Client, base: &str, id: &str) -> reqwest::Response {
    client
        .get(format!("{base}/internal/scripts/{id}"))
        .send()
        .await
        .unwrap()
}

async fn put_script_with_etag(
    client: &reqwest::Client,
    base: &str,
    id: &str,
    body: &serde_json::Value,
    etag: Option<&str>,
) -> reqwest::Response {
    let mut request = client
        .put(format!("{base}/internal/scripts/{id}"))
        .json(body);
    if let Some(etag) = etag {
        request = request.header(reqwest::header::IF_MATCH, etag);
    }
    request.send().await.unwrap()
}

async fn put_script(
    client: &reqwest::Client,
    base: &str,
    id: &str,
    body: &serde_json::Value,
) -> reqwest::Response {
    let view = view_script(client, base, id).await;
    let etag = view
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    put_script_with_etag(client, base, id, body, etag.as_deref()).await
}

async fn replay_content(client: &reqwest::Client, base: &str) -> Vec<String> {
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&group_chat_body())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    chunk_contents(&resp.text().await.unwrap())
}

#[tokio::test]
async fn script_view_edit_roundtrip_and_replays() {
    let work = temp_dir("script-edit");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();

    // 查看：保持 upstream API，正常状态直接返回完整剧本 JSON
    let view: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(view["meta"]["id"], "s1");

    // 先回放一次预热 ScriptLoader 缓存，覆盖真实的“查看前已使用剧本”流程。
    assert_eq!(replay_content(&client, &base).await, vec!["你", "好"]);

    // 编辑：把首 chunk 内容改为 X
    let mut script = view.clone();
    script["nodes"][0]["response"]["chunks"][0]["delta"] = serde_json::json!("X");
    let resp = put_script(&client, &base, "s1", &script).await;
    assert_eq!(resp.status(), 204, "编辑应成功");

    // 重看确认生效
    let view2: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        view2["nodes"][0]["response"]["chunks"][0]["delta"], "X",
        "编辑内容未生效"
    );

    // 缓存已预热时，编辑仍应在下次回放立即生效（无需重启）。
    assert_eq!(replay_content(&client, &base).await, vec!["X", "好"]);

    // telemetry 含 script_updated（source=web_edit）
    let events: serde_json::Value = client
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "script_updated" && e["detail"]["source"] == "web_edit"),
        "missing script_updated event: {events}"
    );
}

#[tokio::test]
async fn invalid_edits_rejected_and_store_unchanged() {
    let work = temp_dir("script-invalid");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let view: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();

    // node_count 不一致
    let mut bad = view.clone();
    bad["meta"]["node_count"] = serde_json::json!(99);
    assert_eq!(put_script(&client, &base, "s1", &bad).await.status(), 422);

    // 改版本
    let mut bad = view.clone();
    bad["meta"]["version"] = serde_json::json!(2);
    assert_eq!(put_script(&client, &base, "s1", &bad).await.status(), 422);

    // body id 与路径不一致
    let mut bad = view.clone();
    bad["meta"]["id"] = serde_json::json!("other");
    assert_eq!(put_script(&client, &base, "s1", &bad).await.status(), 422);

    // 空 match_key
    let mut bad = view.clone();
    bad["nodes"][0]["match_key"]["value"] = serde_json::json!("");
    assert_eq!(put_script(&client, &base, "s1", &bad).await.status(), 422);

    // 仓库未被改动
    let after: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        after["nodes"][0]["response"]["chunks"][0]["delta"], "你",
        "非法编辑不应改动仓库"
    );
}

#[tokio::test]
async fn missing_and_corrupted_scripts_blocked_from_edit() {
    let work = temp_dir("script-health");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();

    // 缺失：GET 404 / PUT 404
    assert_eq!(view_script(&client, &base, "nope").await.status(), 404);
    let body = serde_json::json!({
        "meta": {
            "id": "nope",
            "name": "nope",
            "version": 1,
            "created_at_us": 0,
            "node_count": 1
        },
        "nodes": [{
            "match_key": {"type": "prefix", "value": "hello"},
            "response": {"chunks": [{"delta": "x", "ts_ms": 0}], "ttft_ms": 0},
            "weight": 1.0
        }]
    });
    assert_eq!(
        put_script(&client, &base, "nope", &body).await.status(),
        404
    );

    // 损毁：向 nodes 文件追加坏行
    let nodes_path = scripts.join("s1").join("v1.nodes.jsonl");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&nodes_path)
        .unwrap();
    writeln!(f, "{{\"broken\": true}}").unwrap();

    // GET → 200 + status corrupted（只读展示）
    let view: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(view["status"], "corrupted");

    // PUT → 409 禁止修改
    let resp = put_script(
        &client,
        &base,
        "s1",
        &serde_json::json!({
            "meta": {
                "id": "s1",
                "name": "sample",
                "version": 1,
                "created_at_us": 0,
                "node_count": 1
            },
            "nodes": [{
                "match_key": {"type": "prefix", "value": "hello"},
                "response": {"chunks": [{"delta": "ok", "ts_ms": 0}], "ttft_ms": 0},
                "weight": 1.0
            }]
        }),
    )
    .await;
    assert_eq!(resp.status(), 409, "损毁剧本禁止修改");

    // 健康扫描暴露 corrupted
    let health: serde_json::Value = client
        .get(format!("{base}/internal/scripts/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let arr = health.as_array().expect("health list");
    assert!(
        arr.iter()
            .any(|h| h["id"] == "s1" && h["status"] == "corrupted"),
        "health scan should expose corrupted: {health}"
    );
}

#[tokio::test]
async fn recording_built_before_edit_merges_with_committed_edit() {
    let work = temp_dir("record-edit-interleave");
    let store = create_store(&ScriptStoreConfig {
        root: work.join("scripts"),
    })
    .unwrap();
    store.put_script(&sample_script()).unwrap();

    let incoming = ScriptBuilder::new()
        .build(&Trajectory {
            session_id: "s1".to_string(),
            group: String::new(),
            provider: "dashscope".to_string(),
            model: "GLM-5.2".to_string(),
            request: NormalizedRequest {
                model: "GLM-5.2".to_string(),
                role_seq: vec!["user".to_string()],
                content_sig: "recorded-after-edit".to_string(),
                has_tools: false,
            },
            chunks: vec![ChunkRecord {
                raw: None,
                delta: "recorded".to_string(),
                ts_ms: 10,
                tool_calls: vec![],
            }],
            ttft_ms: 10,
            tpot_ms: None,
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: None,
            output_duration_us: None,
            total_duration_us: None,
            started_at_us: None,
            hook_operation: None,
            request_raw: None,
            finish_reason: Some("stop".to_string()),
        })
        .unwrap();

    let snapshot = store.get_script_snapshot("s1").unwrap();
    let mut edited = snapshot.script;
    edited.nodes[0].response.chunks[0].delta = "edited".to_string();
    let committed = store
        .replace_script("s1", snapshot.revision, &edited)
        .unwrap();

    let merged = store.merge_script_live(&incoming).unwrap();
    assert_eq!(merged.meta.version, 1);
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(merged.nodes[0].response.chunks[0].delta, "edited");
    assert_eq!(merged.nodes[1].response.chunks[0].delta, "recorded");
    assert!(matches!(
        store.replace_script("s1", committed.revision, &edited),
        Err(agent_cassette::common::helpers::error::Error::Precondition(
            _
        ))
    ));
}

#[tokio::test]
async fn stale_web_edit_is_rejected() {
    let work = temp_dir("script-stale-edit");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();

    let stale_response = view_script(&client, &base, "s1").await;
    let stale_etag = stale_response
        .headers()
        .get(reqwest::header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let stale: serde_json::Value = stale_response.json().await.unwrap();

    assert_eq!(
        put_script_with_etag(&client, &base, "s1", &stale, None)
            .await
            .status(),
        428
    );

    let mut first = stale.clone();
    first["nodes"][0]["response"]["chunks"][0]["delta"] = serde_json::json!("first");
    assert_eq!(put_script(&client, &base, "s1", &first).await.status(), 204);

    let mut second = stale;
    second["nodes"][0]["response"]["chunks"][0]["delta"] = serde_json::json!("stale");
    assert_eq!(
        put_script_with_etag(&client, &base, "s1", &second, Some(&stale_etag))
            .await
            .status(),
        412
    );
    let current: serde_json::Value = view_script(&client, &base, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        current["nodes"][0]["response"]["chunks"][0]["delta"],
        "first"
    );
}

#[tokio::test]
async fn malformed_latest_meta_stays_corrupted_after_restart() {
    let work = temp_dir("script-meta-corrupted");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let first = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    assert_eq!(view_script(&client, &first, "s1").await.status(), 200);

    std::fs::write(scripts.join("s1/v2.meta.json"), b"{broken").unwrap();
    let restarted = start_gateway(
        &scripts,
        &work.join("telemetry-restarted.ndjson"),
        free_port(),
        "direct",
        vec![],
    )
    .await;

    let view: serde_json::Value = view_script(&client, &restarted, "s1")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(view["status"], "corrupted");
    assert_eq!(view["version"], 2);
    assert_eq!(
        put_script(
            &client,
            &restarted,
            "s1",
            &serde_json::to_value(sample_script()).unwrap(),
        )
        .await
        .status(),
        409
    );
}

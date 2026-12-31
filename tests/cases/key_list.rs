//! 剧本同 key 多候选与选择策略（UC-18）：跨剧本候选列表 + select 策略的 container 级真实 e2e。

use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode, StructuredKey,
};

use crate::common::*;

fn prefix_script(id: &str, created_at_us: u64, delta: &str, weight: f32) -> Script {
    Script {
        meta: ScriptMeta {
            id: id.to_string(),
            name: id.to_string(),
            version: 1,
            created_at_us,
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
                chunks: vec![RecordedChunk {
                    raw: None,
                    delta: delta.to_string(),
                    ts_ms: 0,
                    tool_calls: vec![],
                }],
                ttft_ms: 0,
                tpot_ms: None,
                prompt_tokens: None,
                cached_tokens: None,
                output_tokens: None,
                output_duration_us: None,
                finish_reason: Some("stop".to_string()),
            },
            hook: None,
            weight,
        }],
        request_raw: None,
    }
}

fn structured_script(id: &str, created_at_us: u64, delta: &str, key: StructuredKey) -> Script {
    let mut script = prefix_script(id, created_at_us, delta, 1.0);
    script.nodes[0].match_key = MatchKey::Structured(key);
    script
}

async fn put_select(client: &reqwest::Client, base: &str, select: &str) {
    let resp = client
        .put(format!("{base}/internal/policy"))
        .json(&serde_json::json!({
            "mode": "replay",
            "seed": 42,
            "shaping": {"mode": "direct", "direct": {"ttft_ms": 5, "tpot_ms": 5}},
            "fault": {"enabled": false},
            "proxy": {"recording": false},
            "matcher_select": select
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204, "policy put failed");
}

async fn replay_once(
    client: &reqwest::Client,
    base: &str,
    body: &serde_json::Value,
) -> Vec<String> {
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    chunk_contents(&resp.text().await.unwrap())
}

async fn record_session(
    client: &reqwest::Client,
    base: &str,
    session: &str,
    body: &serde_json::Value,
) {
    let resp = client
        .post(format!(
            "{base}/mode/record/sessions/{session}/v1/chat/completions"
        ))
        .json(body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "record session {session} failed");
    let _ = resp.text().await.unwrap();
}

#[tokio::test]
async fn same_key_multiple_scripts_select_latest_by_default() {
    let work = temp_dir("keylist-latest");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![
            prefix_script("aaa", 100, "AAA", 1.0),
            prefix_script("bbb", 200, "BBB", 1.0),
        ],
    )
    .await;
    let client = reqwest::Client::new();

    // 默认 select=latest：取 created_at_us 更大的 bbb
    assert_eq!(
        replay_once(&client, &base, &group_chat_body()).await,
        vec!["BBB"]
    );

    // telemetry 应记录 candidates=2 与 select=latest
    let events: serde_json::Value = client
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let arr = events.as_array().expect("telemetry list");
    assert!(
        arr.iter().any(|e| {
            e["kind"] == "replay.match"
                && e["detail"]["candidates"] == 2
                && e["detail"]["select"] == "latest"
                && e["detail"]["script"] == "bbb"
        }),
        "missing replay.match candidates/select telemetry: {events}"
    );
}

#[tokio::test]
async fn select_policy_hot_swaps_and_stays_deterministic() {
    let work = temp_dir("keylist-select");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![
            prefix_script("aaa", 100, "AAA", 9.0),
            prefix_script("bbb", 200, "BBB", 1.0),
        ],
    )
    .await;
    let client = reqwest::Client::new();

    // 热切 first：取 created_at_us 更小的 aaa
    put_select(&client, &base, "first").await;
    assert_eq!(
        replay_once(&client, &base, &group_chat_body()).await,
        vec!["AAA"]
    );

    // seed：同种子重复请求结果一致（可复现）
    put_select(&client, &base, "seed").await;
    let first = replay_once(&client, &base, &group_chat_body()).await;
    let second = replay_once(&client, &base, &group_chat_body()).await;
    assert_eq!(first, second, "seed 选择应可复现");

    // 兼容读取旧值 seeded，但策略快照只输出规范值 seed。
    put_select(&client, &base, "seeded").await;
    let policy: serde_json::Value = client
        .get(format!("{base}/internal/policy"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(policy["matcher_select"], "seed");

    // weighted：同种子重复请求结果一致（weight 9:1，固定种子下选择确定）
    put_select(&client, &base, "weighted").await;
    let w1 = replay_once(&client, &base, &group_chat_body()).await;
    let w2 = replay_once(&client, &base, &group_chat_body()).await;
    assert_eq!(w1, w2, "weighted 选择应可复现");
}

#[tokio::test]
async fn select_only_uses_candidates_from_one_structured_key_equivalence_class() {
    let work = temp_dir("keylist-structured-equivalence");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let primary = StructuredKey {
        model: None,
        first_role: Some("user".to_string()),
        prefix: None,
    };
    let same_score_but_different_key = StructuredKey {
        model: None,
        first_role: None,
        prefix: Some("hello worl".to_string()),
    };
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![
            structured_script("aaa", 100, "AAA", primary.clone()),
            structured_script("bbb", 200, "BBB", primary),
            structured_script("zzz", 300, "WRONG-KEY", same_score_but_different_key),
        ],
    )
    .await;
    let client = reqwest::Client::new();

    // 两个 structured key 都得到 10 分，但策略只能在稳定首胜 key 的两个跨剧本候选中选择。
    assert_eq!(
        replay_once(&client, &base, &group_chat_body()).await,
        vec!["BBB"]
    );
    let events: serde_json::Value = client
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(events.as_array().unwrap().iter().any(|event| {
        event["kind"] == "replay.match"
            && event["detail"]["script"] == "bbb"
            && event["detail"]["candidates"] == 2
    }));
}

#[tokio::test]
async fn recording_new_session_after_first_replay_joins_hot_candidate_index() {
    let work = temp_dir("keylist-live-record");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let provider = live_provider();
    let body = chat_body_for_model(&provider.model);
    let base = start_gateway_with_provider(
        &scripts,
        &telemetry_path,
        free_port(),
        "direct",
        vec![],
        Some(provider),
    )
    .await;
    let client = reqwest::Client::new();

    // 用户真实时序：先录制第一个 session，再首次回放建立只有一个候选的热索引。
    record_session(&client, &base, "live-first", &body).await;
    assert!(!replay_once(&client, &base, &body).await.is_empty());

    // 热索引已存在后再录制同请求的新 session；它必须立即成为第二个候选。
    record_session(&client, &base, "live-second", &body).await;
    put_select(&client, &base, "first").await;
    assert!(!replay_once(&client, &base, &body).await.is_empty());
    put_select(&client, &base, "latest").await;
    assert!(!replay_once(&client, &base, &body).await.is_empty());

    let events: serde_json::Value = client
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let events = events.as_array().expect("telemetry list");
    assert!(events.iter().any(|event| {
        event["kind"] == "replay.match"
            && event["detail"]["candidates"] == 2
            && event["detail"]["select"] == "first"
            && event["detail"]["script"] == "live-first"
    }));
    assert!(events.iter().any(|event| {
        event["kind"] == "replay.match"
            && event["detail"]["candidates"] == 2
            && event["detail"]["select"] == "latest"
            && event["detail"]["script"] == "live-second"
    }));
}

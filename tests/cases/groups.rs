use crate::common::*;

#[tokio::test]
async fn service_group_coexists_and_isolates() {
    let work = temp_dir("groups");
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

    // 创建服务组（默认复制全局剧本集）
    let resp = client
        .post(format!("{base}/internal/groups"))
        .json(&serde_json::json!({"id": "g1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);

    // 组级 replay 路径可用
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    let text = resp.text().await.unwrap();
    assert!(chunk_contents(&text).iter().any(|c| c.contains("你")));

    // 默认组 /mode/replay/... 与旧裸路径并存
    for path in [
        format!("{base}/mode/replay/v1/chat/completions"),
        format!("{base}/v1/chat/completions"),
    ] {
        let resp = client.post(&path).json(&body).send().await.unwrap();
        assert_eq!(resp.status(), 200, "path {path}");
    }

    // 组级故障注入只影响本组
    let policy = serde_json::json!({
        "mode": "replay",
        "seed": 42,
        "shaping": {"mode": "direct", "direct": {"ttft_ms": 0, "tpot_ms": 0}},
        "fault": {"enabled": true, "error_code": "rate_limit_exceeded"},
        "proxy": {}
    });
    let resp = client
        .put(format!("{base}/internal/groups/g1/policy"))
        .json(&policy)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    let text = resp.text().await.unwrap();
    assert!(text.contains("rate_limit_exceeded"), "{text}");
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "默认组不应受组级故障影响");

    // 候选剧本收窄只影响本组
    let resp = client
        .put(format!("{base}/internal/groups/g1/scripts"))
        .json(&serde_json::json!({"candidates": ["not-exist"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502, "组候选集收窄后应无匹配");
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "默认组候选集不受影响");

    // 删除组不影响默认组
    let resp = client
        .delete(format!("{base}/internal/groups/g1"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404, "删除后组路径应 404");
    let resp = client
        .post(format!("{base}/mode/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "删除组后默认组仍可用");
}

use crate::common::*;

#[tokio::test]
async fn control_plane_runtime_apis() {
    let work = temp_dir("controlapi");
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

    // 治理运行时调整：开启 1 req/s 后转发被限流，关闭后恢复（provider 不可达 → 502）
    let resp = client
        .put(format!("{base}/internal/governance"))
        .json(&serde_json::json!({"enabled": true, "rate_per_sec": 1, "burst": 1}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .get(format!("{base}/internal/governance"))
        .send()
        .await
        .unwrap();
    let cfg: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(cfg["rate_per_sec"], 1);

    let path = format!("{base}/mode/forward/v1/chat/completions");
    let _ = client.post(&path).json(&body).send().await.unwrap();
    let resp = client.post(&path).json(&body).send().await.unwrap();
    assert_eq!(resp.status(), 400, "开启限流后第二个转发请求应被限流");
    let resp = client
        .put(format!("{base}/internal/governance"))
        .json(&serde_json::json!({"enabled": false, "rate_per_sec": 100, "burst": 200}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client.post(&path).json(&body).send().await.unwrap();
    assert_eq!(resp.status(), 502, "关闭限流后应恢复为 provider 不可达错误");

    // 计费与遥测读取
    let resp = client
        .get(format!("{base}/internal/billing"))
        .send()
        .await
        .unwrap();
    let billing: serde_json::Value = resp.json().await.unwrap();
    assert!(billing["billed_tokens"].is_number());
    let resp = client
        .get(format!("{base}/internal/telemetry?limit=10"))
        .send()
        .await
        .unwrap();
    let events: serde_json::Value = resp.json().await.unwrap();
    assert!(events.as_array().map(|a| a.len() > 0).unwrap_or(false));

    // 组 modes 运行期收窄 + matcher 热切换
    let resp = client
        .post(format!("{base}/internal/groups"))
        .json(&serde_json::json!({"id": "g1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let resp = client
        .put(format!("{base}/internal/groups/g1/modes"))
        .json(&serde_json::json!({"mode_enable": {"replay": true}}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .post(format!("{base}/groups/g1/forward/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404, "组 modes 收窄后 forward 应 404");
    let resp = client
        .post(format!("{base}/groups/g1/replay/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // matcher 热切 exact：内容签名不严格相等 → 无匹配
    let resp = client
        .put(format!("{base}/internal/groups/g1/policy"))
        .json(&serde_json::json!({
            "mode": "replay",
            "seed": 42,
            "shaping": {"mode": "direct", "direct": {"ttft_ms": 0, "tpot_ms": 0}},
            "fault": {},
            "proxy": {},
            "matcher": "exact"
        }))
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
    assert_eq!(
        resp.status(),
        502,
        "exact 匹配下请求内容与剧本签名不一致应无匹配"
    );

    // model 整形热切：可回放且不出错
    let resp = client
        .put(format!("{base}/internal/groups/g1/policy"))
        .json(&serde_json::json!({
            "mode": "replay",
            "seed": 42,
            "shaping": {"mode": "model", "direct": {"ttft_ms": 0, "tpot_ms": 0}},
            "fault": {},
            "proxy": {},
            "model": {"ttft_ms": 5, "tpot_ms": 5, "queue_limit": 10, "cache_hit_rate": 0.5, "tokens_per_ms": 100.0, "pd_separated": false}
        }))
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
    assert_eq!(resp.status(), 200, "model 整形热切后应正常回放");
}

/// 剧本管理端点往返：导入（版本递增）→ 详情 → 导出 → 删除。
#[tokio::test]
async fn script_management_roundtrip() {
    let work = temp_dir("script-mgmt");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(&scripts, &telemetry_path, port, "direct", vec![]).await;
    let client = reqwest::Client::new();

    let import_body = serde_json::json!({
        "provider": "openai",
        "script": {
            "meta": {"id": "imp1", "name": "imported", "version": 0, "created_at_us": 1, "node_count": 1},
            "nodes": [{
                "match_key": {"type": "prefix", "value": "hello"},
                "response": {"chunks": [{"delta": "hi", "ts_ms": 0}], "ttft_ms": 5, "finish_reason": "stop"},
                "weight": 1.0
            }]
        }
    });

    // 导入：新 id 为 v1；重复导入追加 v2
    let resp = client
        .post(format!("{base}/internal/scripts"))
        .json(&import_body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let meta: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(meta["id"], "imp1");
    assert_eq!(meta["version"], 1);
    let resp = client
        .post(format!("{base}/internal/scripts"))
        .json(&import_body)
        .send()
        .await
        .unwrap();
    let meta: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(meta["version"], 2, "重复导入应追加新版本");

    // 详情：节点与版本一致
    let resp = client
        .get(format!("{base}/internal/scripts/imp1"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let detail: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(detail["meta"]["version"], 2);
    assert_eq!(detail["nodes"].as_array().unwrap().len(), 1);

    // 导出：自描述格式
    let resp = client
        .get(format!("{base}/internal/scripts/imp1/export"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let export: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(export["provider"], "openai");
    assert_eq!(export["script"]["meta"]["id"], "imp1");

    // 删除：204，随后详情 404
    let resp = client
        .delete(format!("{base}/internal/scripts/imp1"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);
    let resp = client
        .get(format!("{base}/internal/scripts/imp1"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404, "删除后详情应 404");
}

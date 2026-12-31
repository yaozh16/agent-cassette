//! 回放锁带 e2e：游标按序 / 重试幂等 / 重同步 / 并发实例互不踩 / 无锁降级。
//!
//! 真实网关 + 真实磁带 + 真实 HTTP 请求。录制多轮会话（4 节点，含同前缀
//! 分叉），验证锁带路由的三级匹配路径。

use crate::common::{free_port, start_gateway, temp_dir};

fn multi_turn_script() -> agent_cassette::common::contracts::script::Script {
    use agent_cassette::common::contracts::script::*;
    let node = |prefix: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Prefix(prefix.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                raw: None,
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    Script {
        meta: ScriptMeta {
            id: "lock-tape".to_string(),
            name: "lock test".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 4,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![
            node("hello", "greeting"),
            node("hello world", "second"),
            node("hello world again", "third"),
            node("goodbye", "farewell"),
        ],
        request_raw: None,
    }
}

async fn send(base: &str, path: &str, content: &str) -> (reqwest::StatusCode, String) {
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}{path}"))
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": content}],
            "stream": true,
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    (status, text)
}

fn first_delta(text: &str) -> String {
    for line in text.lines() {
        if let Some(data) = line.strip_prefix("data: ") {
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(d) = v["choices"][0]["delta"]["content"].as_str() {
                    return d.to_string();
                }
            }
        }
    }
    String::new()
}

/// 按序回放：4 个请求依次到达，游标快路径（tier=cursor）逐个命中。
#[tokio::test]
async fn locked_replay_walks_nodes_in_order() {
    let work = temp_dir("lock-order");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/sessions/lock-tape/agent-1/v1/chat/completions";
    let (s1, r1) = send(&base, path, "hello").await;
    assert_eq!(s1, reqwest::StatusCode::OK);
    assert_eq!(first_delta(&r1), "greeting", "node 0: {r1}");
    let (s2, r2) = send(&base, path, "hello world").await;
    assert_eq!(s2, reqwest::StatusCode::OK);
    assert_eq!(first_delta(&r2), "second", "node 1: {r2}");
    let (s3, r3) = send(&base, path, "hello world again").await;
    assert_eq!(s3, reqwest::StatusCode::OK);
    assert_eq!(first_delta(&r3), "third", "node 2: {r3}");
    let (s4, r4) = send(&base, path, "goodbye").await;
    assert_eq!(s4, reqwest::StatusCode::OK);
    assert_eq!(first_delta(&r4), "farewell", "node 3: {r4}");
}

/// 重试幂等：同一请求重发，返回前一节点响应（tier=retry），游标不动。
#[tokio::test]
async fn locked_replay_retry_is_idempotent() {
    let work = temp_dir("lock-retry");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/sessions/lock-tape/agent-1/v1/chat/completions";
    let (_, r1) = send(&base, path, "hello").await;
    assert_eq!(first_delta(&r1), "greeting");
    // 同一请求重发 → 前一节点响应（retry）
    let (s2, r2) = send(&base, path, "hello").await;
    assert_eq!(s2, reqwest::StatusCode::OK);
    assert_eq!(
        first_delta(&r2),
        "greeting",
        "retry should return same node: {r2}"
    );
    // 然后正常推进到 node 1
    let (_, r3) = send(&base, path, "hello world").await;
    assert_eq!(
        first_delta(&r3),
        "second",
        "after retry, cursor unchanged: {r3}"
    );
}

/// 重同步：跳过中间节点直接发后面的请求（模拟异步交错），内容寻址找到
/// 正确的节点（tier=resync），游标更新。
#[tokio::test]
async fn locked_replay_resync_on_out_of_order() {
    let work = temp_dir("lock-resync");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/sessions/lock-tape/agent-1/v1/chat/completions";
    // 跳过 node 0，直接发 node 3 的内容（"goodbye"）
    let (s1, r1) = send(&base, path, "goodbye").await;
    assert_eq!(s1, reqwest::StatusCode::OK);
    assert_eq!(
        first_delta(&r1),
        "farewell",
        "resync should find node 3: {r1}"
    );
    // 然后回到 node 0（模拟另一条流交错）
    let (_, r2) = send(&base, path, "hello").await;
    assert_eq!(first_delta(&r2), "greeting", "resync back to node 0: {r2}");
    // 再到 node 1
    let (_, r3) = send(&base, path, "hello world").await;
    assert_eq!(first_delta(&r3), "second", "resync forward to node 1: {r3}");
}

/// 并发实例互不踩：两个 agent 实例各自走完磁带，互不干扰。
#[tokio::test]
async fn locked_replay_concurrent_instances_isolated() {
    let work = temp_dir("lock-concurrent");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path_a = "/mode/replay/sessions/lock-tape/agent-a/v1/chat/completions";
    let path_b = "/mode/replay/sessions/lock-tape/agent-b/v1/chat/completions";
    // agent-a 走第一步
    let (_, ra1) = send(&base, path_a, "hello").await;
    assert_eq!(first_delta(&ra1), "greeting");
    // agent-b 从头开始（游标独立，不受 agent-a 推进影响）
    let (_, rb1) = send(&base, path_b, "hello").await;
    assert_eq!(
        first_delta(&rb1),
        "greeting",
        "agent-b should get node 0: {rb1}"
    );
    // agent-a 推进到第二步
    let (_, ra2) = send(&base, path_a, "hello world").await;
    assert_eq!(
        first_delta(&ra2),
        "second",
        "agent-a should get node 1: {ra2}"
    );
    // agent-b 仍在第一步之后
    let (_, rb2) = send(&base, path_b, "hello world").await;
    assert_eq!(
        first_delta(&rb2),
        "second",
        "agent-b should get node 1: {rb2}"
    );
}

/// 无锁降级：不使用 instance 路径，走全局内容匹配（原有行为不变）。
#[tokio::test]
async fn unlocked_replay_still_works_with_global_matching() {
    let work = temp_dir("lock-unlocked");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/v1/chat/completions";
    let (s1, r1) = send(&base, path, "hello").await;
    assert_eq!(s1, reqwest::StatusCode::OK);
    assert_eq!(
        first_delta(&r1),
        "greeting",
        "global match should still work: {r1}"
    );
}

/// subagent 异步交错：两条独立对话链（parent + subagent）在同一磁带内，
/// 交错发送请求，per-chain 游标不跳、每个请求拿到正确响应。
#[tokio::test]
async fn locked_replay_subagent_interleaving_per_chain() {
    use agent_cassette::common::contracts::script::*;
    let node = |prefix: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Prefix(prefix.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                raw: None,
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    // 磁带模拟录制时的交错序：parent 2轮 → subagent 2轮 → parent 1轮
    // 两条链的前缀完全独立（"fix" vs "analyze"）
    let script = Script {
        meta: ScriptMeta {
            id: "interleave-tape".to_string(),
            name: "interleave".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 5,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![
            node("fix the bug", "parent-1"),
            node("fix the bug done now test", "parent-2"),
            node("analyze src/main.rs", "sub-1"),
            node("analyze src/main.rs found issue check line", "sub-2"),
            node("fix the bug done now test passed commit", "parent-3"),
        ],
        request_raw: None,
    };
    let work = temp_dir("lock-interleave");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![script],
    )
    .await;
    let path = "/mode/replay/sessions/interleave-tape/agent-1/v1/chat/completions";

    // 回放时调度变了：P1 → S1 → P2 → S2 → P3（subagent 先于 parent 第二轮）
    let (_, r1) = send(&base, path, "fix the bug").await;
    assert_eq!(first_delta(&r1), "parent-1", "P1: {r1}");

    let (_, r2) = send(&base, path, "analyze src/main.rs").await;
    assert_eq!(first_delta(&r2), "sub-1", "S1 (subagent starts): {r2}");

    // P2 到达时 parent 链的游标在节点1（subagent 链的游标在节点2）
    // Per-chain: P2 应该走 parent 链的 cursor，而不是跳到 subagent 的位置
    let (_, r3) = send(&base, path, "fix the bug done now test").await;
    assert_eq!(
        first_delta(&r3),
        "parent-2",
        "P2 (parent chain, not sub): {r3}"
    );

    let (_, r4) = send(&base, path, "analyze src/main.rs found issue check line").await;
    assert_eq!(first_delta(&r4), "sub-2", "S2 (subagent chain): {r4}");

    let (_, r5) = send(&base, path, "fix the bug done now test passed commit").await;
    assert_eq!(
        first_delta(&r5),
        "parent-3",
        "P3 (parent chain final): {r5}"
    );
}

/// 遥测验证：交错场景下 tier 分布（首次 resync 后，同链后续应走 cursor）。
#[tokio::test]
async fn locked_replay_interleave_tier_distribution() {
    use agent_cassette::common::contracts::script::*;
    let node = |prefix: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Prefix(prefix.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                raw: None,
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    let script = Script {
        meta: ScriptMeta {
            id: "tier-tape".to_string(),
            name: "tier".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 4,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![
            node("alpha", "a1"),
            node("alpha next", "a2"),
            node("beta", "b1"),
            node("beta more", "b2"),
        ],
        request_raw: None,
    };
    let work = temp_dir("lock-tier-dist");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![script],
    )
    .await;
    let path = "/mode/replay/sessions/tier-tape/agent-1/v1/chat/completions";

    // alpha 链走 2 步，beta 链走 2 步，交错：A1 B1 A2 B2
    let _ = send(&base, path, "alpha").await; // cursor（首条链）
    let _ = send(&base, path, "beta").await; // resync（新链）
    let _ = send(&base, path, "alpha next").await; // cursor（alpha 链续）
    let _ = send(&base, path, "beta more").await; // cursor（beta 链续）

    let events: Vec<serde_json::Value> = reqwest::Client::new()
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let locked: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "replay.match" && e["detail"]["mode"] == "locked")
        .collect();
    // Ring buffer 逆序返回，反转为时间正序。
    let tiers: Vec<&str> = locked
        .iter()
        .rev()
        .map(|e| e["detail"]["tier"].as_str().unwrap_or(""))
        .collect();
    // A1=cursor, B1=resync（新链）, A2=cursor（alpha链不跳）, B2=cursor（beta链不跳）
    assert_eq!(
        tiers,
        vec!["cursor", "resync", "cursor", "cursor"],
        "expected per-chain cursor (no jumping), got: {tiers:?}"
    );
}
#[tokio::test]
async fn locked_replay_emits_tier_telemetry() {
    let work = temp_dir("lock-telemetry");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/sessions/lock-tape/agent-1/v1/chat/completions";
    let _ = send(&base, path, "hello").await;
    let _ = send(&base, path, "hello world").await;
    let events: Vec<serde_json::Value> = reqwest::Client::new()
        .get(format!("{base}/internal/telemetry?limit=50"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let match_events: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "replay.match")
        .collect();
    assert!(match_events.len() >= 2, "events: {events:?}");
    let tiers: Vec<&str> = match_events
        .iter()
        .map(|e| e["detail"]["tier"].as_str().unwrap_or(""))
        .collect();
    assert!(
        tiers.contains(&"cursor"),
        "expected cursor tier, got: {tiers:?}"
    );
}

/// 链内内容漂移（tool 输出含时间戳等易变内容）：请求属于链但与下一节点
/// key 不匹配时，游标信任序列顺序继续推进（tier=sequential），
/// 不回退内容搜索，后续请求恢复正常命中——序列不乱、不死循环。
#[tokio::test]
async fn locked_replay_sequential_on_content_drift() {
    let work = temp_dir("lock-sequential");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![multi_turn_script()],
    )
    .await;
    let path = "/mode/replay/sessions/lock-tape/agent-1/v1/chat/completions";

    let (_, r1) = send(&base, path, "hello").await;
    assert_eq!(first_delta(&r1), "greeting");

    let (_, r2) = send(&base, path, "hello drift").await;
    assert_eq!(
        first_delta(&r2),
        "second",
        "drift within chain must still advance to node 1, got: {r2}"
    );

    let (_, r3) = send(&base, path, "hello world again").await;
    assert_eq!(
        first_delta(&r3),
        "third",
        "sequence must continue normally after drift, got: {r3}"
    );

    let events: Vec<serde_json::Value> = reqwest::Client::new()
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let locked: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "replay.match" && e["detail"]["mode"] == "locked")
        .collect();
    let tiers: Vec<&str> = locked
        .iter()
        .rev()
        .map(|e| e["detail"]["tier"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        tiers,
        vec!["cursor", "sequential", "cursor"],
        "expected drift-tolerant tiers, got: {tiers:?}"
    );
}

/// 漂移发生在链中部（last_matched 的 key 已不再前缀匹配请求）时，
/// 严格归属判定失效：链根（基础提示词）key 稳定，接管归属判定，
/// sequential 仍按游标推进；随后重发已命中节点仍幂等（retry）。
/// 复现真实 ls -la 时间戳漂移场景：漂移点之后的每一轮都走根归属。
#[tokio::test]
async fn locked_replay_root_ownership_on_mid_chain_drift() {
    use agent_cassette::common::contracts::script::*;
    let node = |key: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Prefix(key.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                raw: None,
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    let script = Script {
        meta: ScriptMeta {
            id: "root-drift-tape".to_string(),
            name: "root drift".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 3,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![
            node("alpha", "a1"),
            node("alpha one", "a2"),
            node("alpha one two", "a3"),
        ],
        request_raw: None,
    };
    let work = temp_dir("lock-root-drift");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![script],
    )
    .await;
    let path = "/mode/replay/sessions/root-drift-tape/agent-1/v1/chat/completions";

    let (_, r1) = send(&base, path, "alpha").await;
    assert_eq!(first_delta(&r1), "a1");

    let (_, r2) = send(&base, path, "alpha one").await;
    assert_eq!(first_delta(&r2), "a2");

    // 漂移：请求与 last_matched(node 1) 的 key 不再前缀匹配，
    // 但仍以链根(node 0) key 为前缀 → 根归属 + sequential 推进。
    let (_, r3) = send(&base, path, "alpha oops timestamp differs").await;
    assert_eq!(
        first_delta(&r3),
        "a3",
        "mid-chain drift must advance via root ownership, got: {r3}"
    );

    // 重发已命中节点：幂等 retry。
    let (_, r4) = send(&base, path, "alpha one two").await;
    assert_eq!(first_delta(&r4), "a3");

    let events: Vec<serde_json::Value> = reqwest::Client::new()
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let locked: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "replay.match" && e["detail"]["mode"] == "locked")
        .collect();
    let tiers: Vec<&str> = locked
        .iter()
        .rev()
        .map(|e| e["detail"]["tier"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        tiers,
        vec!["cursor", "cursor", "sequential", "retry"],
        "expected root-ownership drift tiers, got: {tiers:?}"
    );
}

/// Exact 键链的归属判定恒真：漂移容忍的 sequential 不得据此吞掉
/// 未命中请求——不匹配的请求应 miss（502），而不是顺序返回游标节点。
#[tokio::test]
async fn locked_replay_exact_keys_miss_instead_of_sequential() {
    use agent_cassette::common::contracts::script::*;
    let node = |key: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Exact(key.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                raw: None,
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    let script = Script {
        meta: ScriptMeta {
            id: "exact-tape".to_string(),
            name: "exact".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 2,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![node("ping", "pong"), node("echo", "echoed")],
        request_raw: None,
    };
    let work = temp_dir("lock-exact");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![script],
    )
    .await;
    let path = "/mode/replay/sessions/exact-tape/agent-1/v1/chat/completions";

    let (_, r1) = send(&base, path, "ping").await;
    assert_eq!(first_delta(&r1), "pong");

    let (status, _) = send(&base, path, "unrelated request").await;
    assert_eq!(
        status,
        reqwest::StatusCode::BAD_GATEWAY,
        "exact-key miss must 502, not sequential swallow"
    );

    let (_, r3) = send(&base, path, "ping").await;
    assert_eq!(first_delta(&r3), "pong", "retry stays idempotent");
}

/// 跨日回放：agent 框架系统提示词中的日期被归一化为 <DATE>，
/// 录制日与回放日不同 → content_sig 仍相同 → 首轮 cursor 命中。
#[tokio::test]
async fn locked_replay_cross_day_date_normalization() {
    use agent_cassette::common::contracts::script::*;
    let node = |prefix: &str, delta: &str| ScriptNode {
        match_key: MatchKey::Prefix(prefix.to_string()),
        response: RecordedResponseData {
            chunks: vec![RecordedChunk {
                delta: delta.to_string(),
                ts_ms: 5,
                tool_calls: vec![],
                raw: None,
            }],
            ttft_ms: 5,
            tpot_ms: Some(5.0),
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: Some(1),
            output_duration_us: Some(5_000),
            finish_reason: Some("stop".to_string()),
            started_at_us: None,
            total_duration_us: None,
        },
        hook: None,
        weight: 1.0,
    };
    // 磁带录制时的 content_sig：录制日期 "Tue Nov 03 2026" 被归一化为 <DATE>
    let script = Script {
        meta: ScriptMeta {
            id: "date-norm-tape".to_string(),
            name: "date norm".to_string(),
            version: 1,
            created_at_us: 1,
            node_count: 1,
            source_session: None,
            provider: Some("test".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![node(
            "You are an agent.\nToday's date: <DATE>\nFix the bug.",
            "cross-day-ok",
        )],
        request_raw: None,
    };
    let work = temp_dir("lock-cross-day");
    let base = start_gateway(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        "direct",
        vec![script],
    )
    .await;
    let path = "/mode/replay/sessions/date-norm-tape/agent-1/v1/chat/completions";

    // 回放日的请求带不同日期 "Fri Nov 07 2026"，
    // 归一化后 content_sig 与磁带 key 相同 → cursor 命中
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}{path}"))
        .json(&serde_json::json!({
            "model": "GLM-5.2",
            "messages": [
                {"role": "system", "content": "You are an agent.\nToday's date: Fri Nov 07 2026\nFix the bug."}
            ],
            "stream": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        200,
        "cross-day replay must match via normalization"
    );
    let text = resp.text().await.unwrap();
    assert_eq!(
        first_delta(&text),
        "cross-day-ok",
        "different date should still serve the recorded response: {text}"
    );

    // 遥测确认 tier=cursor（非 miss/resync）
    let events: Vec<serde_json::Value> = reqwest::Client::new()
        .get(format!("{base}/internal/telemetry?limit=100"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let locked: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "replay.match" && e["detail"]["mode"] == "locked")
        .collect();
    let tier = locked
        .last()
        .and_then(|e| e["detail"]["tier"].as_str())
        .unwrap_or("");
    assert_eq!(tier, "cursor", "cross-day must hit via cursor, got: {tier}");
}

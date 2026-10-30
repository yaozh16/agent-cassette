//! MCP Streamable HTTP 平面 e2e：真实 HTTP fixture server（axum 实现的
//! Streamable HTTP MCP server：JSON / SSE 双形态 + 会话头）+ 真实网关，
//! 录制中继观测 → 磁带 → 回放（内容寻址 + SSE 事件时延 + miss）。

use std::time::Duration;

use axum::response::IntoResponse;

use crate::common::{free_port, start_gateway_with_mcp, temp_dir};

/// 真实 Streamable HTTP MCP fixture server：
/// - initialize → JSON 响应 + Mcp-Session-Id
/// - tools/list → JSON 响应
/// - tools/call → SSE 响应（两个事件，模拟流式工具结果）
/// - 通知（无 id）→ 202
async fn start_fixture_mcp_server() -> String {
    let app = axum::Router::new().route(
        "/mcp",
        axum::routing::post(
            |headers: axum::http::HeaderMap,
             axum::extract::Json(body): axum::extract::Json<serde_json::Value>| async move {
                let id = body.get("id").cloned();
                let method = body.get("method").and_then(|m| m.as_str()).unwrap_or("");
                if id.is_none() {
                    return axum::http::StatusCode::ACCEPTED.into_response();
                }
                let id = id.unwrap_or(serde_json::Value::Null);
                match method {
                    "initialize" => {
                        let mut response = axum::Json(serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "protocolVersion": "2025-03-26",
                                "capabilities": {"tools": {"listChanged": false}},
                                "serverInfo": {"name": "fixture-http", "version": "1.0"},
                            },
                        }))
                        .into_response();
                        response.headers_mut().insert(
                            "mcp-session-id",
                            axum::http::HeaderValue::from_static("upstream-session-42"),
                        );
                        response
                    }
                    "tools/list" => axum::Json(serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"tools": [{"name": "echo", "description": "echo",
                            "inputSchema": {"type": "object"}}]},
                    }))
                    .into_response(),
                    "tools/call" => {
                        // SSE 流式响应：两事件流（工具结果分片）。
                        let first = serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": {"content": [{"type": "text", "text": "part1"}], "isError": false},
                        });
                        let second = serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": {"content": [{"type": "text", "text": "part1part2"}], "isError": false},
                        });
                        let stream = futures::stream::unfold(
                            (Some(first), Some(second), headers.contains_key("x-marker")),
                            |(first, second, marker)| async move {
                                if let Some(event) = first {
                                    tokio::time::sleep(Duration::from_millis(40)).await;
                                    return Some((
                                        Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from(
                                            format!("data: {event}\n\n"),
                                        )),
                                        (None, second, marker),
                                    ));
                                }
                                if let Some(event) = second {
                                    tokio::time::sleep(Duration::from_millis(60)).await;
                                    return Some((
                                        Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from(
                                            format!("data: {event}\n\n"),
                                        )),
                                        (None, None, marker),
                                    ));
                                }
                                None
                            },
                        );
                        axum::response::Response::builder()
                            .status(axum::http::StatusCode::OK)
                            .header("content-type", "text/event-stream")
                            .body(axum::body::Body::from_stream(stream))
                            .unwrap()
                    }
                    _ => (
                        axum::http::StatusCode::OK,
                        axum::Json(serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "error": {"code": -32601, "message": format!("method {method} not found")},
                        })),
                    )
                        .into_response(),
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/mcp")
}

async fn read_body(response: reqwest::Response) -> (reqwest::StatusCode, String, Option<String>) {
    let status = response.status();
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let text = response.text().await.unwrap_or_default();
    (status, text, session)
}

/// 录制：initialize/tools/list JSON + tools/call SSE 全部中继并落带
/// （含 canonical 键、http 元数据与事件时延）。
#[tokio::test]
async fn http_record_relays_and_tapes_all_forms() {
    let work = temp_dir("mcp-http-record");
    let fixture = start_fixture_mcp_server().await;
    let base = start_gateway_with_mcp(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        &work.join("mcp"),
    )
    .await;
    let client = reqwest::Client::new();

    // 注册录制上游。
    let put = client
        .put(format!(
            "{base}/internal/mcp/http/sessions/http-rec/upstream"
        ))
        .json(&serde_json::json!({ "url": fixture }))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    let endpoint = format!("{base}/mcp/record/sessions/http-rec/mcp");

    // initialize：JSON 响应 + 上游会话头透传。
    let (status, body, session) = read_body(
        client
            .post(&endpoint)
            .header("accept", "application/json, text/event-stream")
            .json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(body.contains("fixture-http"), "{body}");
    assert_eq!(session.as_deref(), Some("upstream-session-42"));

    // 通知：202。
    let status = client
        .post(&endpoint)
        .json(&serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, reqwest::StatusCode::ACCEPTED);

    // tools/list：JSON。
    let (status, body, _) = read_body(
        client
            .post(&endpoint)
            .json(&serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(body.contains("\"echo\""), "{body}");

    // tools/call：SSE 两事件中继。
    let response = client
        .post(&endpoint)
        .header("accept", "application/json, text/event-stream")
        .json(
            &serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"echo","arguments":{"b":1,"a":2}}}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        content_type.starts_with("text/event-stream"),
        "{content_type}"
    );
    let sse = response.text().await.unwrap();
    assert!(sse.contains("part1") && sse.contains("part1part2"), "{sse}");

    // 磁带：3 条调用，tools/call 带 sse 元数据与 canonical 键。
    let tape: serde_json::Value = client
        .get(format!("{base}/internal/mcp/sessions/http-rec"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let calls = tape["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[0]["method"], "initialize");
    assert_eq!(
        calls[0]["http"]["content_type"], "json",
        "initialize http meta: {calls:?}"
    );
    let tool_call = &calls[2];
    assert_eq!(
        tool_call["tool_call"]["canonical_args"],
        "{\"a\":2,\"b\":1}"
    );
    assert_eq!(tool_call["http"]["content_type"], "sse");
    let events = tool_call["http"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 2, "sse events: {tool_call}");
    assert!(events[1]["data"].as_str().unwrap().contains("part1part2"));
    assert!(tool_call["duration_us"].as_u64().unwrap() >= 30_000);
}

/// 回放：id 改写 + 合成会话头 + 键序无关命中 + SSE 事件逐个回放 + miss。
#[tokio::test]
async fn http_replay_serves_tape_with_sse_timing() {
    let work = temp_dir("mcp-http-replay");
    let fixture = start_fixture_mcp_server().await;
    let base = start_gateway_with_mcp(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        &work.join("mcp"),
    )
    .await;
    let client = reqwest::Client::new();
    let put = client
        .put(format!(
            "{base}/internal/mcp/http/sessions/http-rp/upstream"
        ))
        .json(&serde_json::json!({ "url": fixture }))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), reqwest::StatusCode::NO_CONTENT);

    // 造带：initialize + tools/call。
    let record_endpoint = format!("{base}/mcp/record/sessions/http-rp/mcp");
    let _ = read_body(
        client
            .post(&record_endpoint)
            .json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let _ = client
        .post(&record_endpoint)
        .json(
            &serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"echo","arguments":{"b":1,"a":2}}}),
        )
        .send()
        .await
        .unwrap()
        .text()
        .await;

    let replay_endpoint = format!("{base}/mcp/replay/sessions/http-rp/mcp");

    // initialize：合成会话头 + id 改写（100）。
    let (status, body, session) = read_body(
        client
            .post(&replay_endpoint)
            .json(&serde_json::json!({"jsonrpc":"2.0","id":100,"method":"initialize","params":{}}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        body.contains("\"id\":100") && body.contains("fixture-http"),
        "{body}"
    );
    assert_eq!(session.as_deref(), Some("mcp-http-rp"));

    // tools/call：键序打乱（{"a":2,"b":1}）仍命中；SSE 两事件逐个回放。
    let started = std::time::Instant::now();
    let response = client
        .post(&replay_endpoint)
        .header("accept", "application/json, text/event-stream")
        .json(
            &serde_json::json!({"jsonrpc":"2.0","id":101,"method":"tools/call",
            "params":{"name":"echo","arguments":{"a":2,"b":1}}}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let sse = response.text().await.unwrap();
    let elapsed = started.elapsed();
    assert!(sse.contains("\"id\":101"), "id rewrite: {sse}");
    assert!(sse.contains("part1") && sse.contains("part1part2"), "{sse}");
    // 两事件时延（录制约 40ms+60ms）：SSE 回放耗时应显著大于直发。
    assert!(
        elapsed >= Duration::from_millis(70),
        "sse replay timing: {elapsed:?}"
    );

    // miss：未知参数 → JSON-RPC error。
    let (status, body, _) = read_body(
        client
            .post(&replay_endpoint)
            .json(
                &serde_json::json!({"jsonrpc":"2.0","id":102,"method":"tools/call",
                "params":{"name":"echo","arguments":{"x":9}}}),
            )
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        body.contains("-32003") && body.contains("mcp tape miss"),
        "{body}"
    );

    // GET 回放 → 405；DELETE 回放 → 200。
    let status = client.get(&replay_endpoint).send().await.unwrap().status();
    assert_eq!(status, reqwest::StatusCode::METHOD_NOT_ALLOWED);
    let status = client
        .delete(&replay_endpoint)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, reqwest::StatusCode::OK);
}

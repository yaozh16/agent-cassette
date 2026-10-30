//! Streamable HTTP 数据面处理器：POST / GET / DELETE 与录制中继、回放应答。

use std::collections::VecDeque;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use futures::StreamExt;

use crate::common::contracts::mcp::{McpHttpEvent, McpHttpMeta, McpReplayRequest};
use crate::gateway::Gateway;

type RelayStream =
    std::pin::Pin<Box<dyn futures::Stream<Item = reqwest::Result<bytes::Bytes>> + Send>>;

struct RelayState {
    upstream: RelayStream,
    buffer: String,
    pending: VecDeque<String>,
    events: Vec<McpHttpEvent>,
    last_emit_us: u64,
    last_data: Option<String>,
    service: Arc<crate::mcp::McpService>,
    session: String,
}

pub fn routes() -> Router<Arc<Gateway>> {
    Router::new().route(
        "/mcp/{mode}/sessions/{session}/mcp",
        post(post_mcp_http)
            .get(get_mcp_http)
            .delete(delete_mcp_http),
    )
}

fn now_us() -> u64 {
    use crate::common::helpers::time::{Clock, SystemClock};
    SystemClock.now_us()
}

fn is_jsonrpc_request(body: &serde_json::Value) -> bool {
    body.get("id").is_some() && body.get("method").is_some()
}

fn rewrite_id(raw: &str, request_id: &Option<serde_json::Value>) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return raw.to_string();
    };
    if let Some(id) = request_id {
        if let Some(object) = value.as_object_mut() {
            object.insert("id".to_string(), id.clone());
        }
    }
    serde_json::to_string(&value).unwrap_or_else(|_| raw.to_string())
}

async fn post_mcp_http(
    State(gw): State<Arc<Gateway>>,
    Path((mode, session)): Path<(String, String)>,
    _headers: HeaderMap,
    axum::extract::Json(body): axum::extract::Json<serde_json::Value>,
) -> Response {
    let request_raw = serde_json::to_string(&body).unwrap_or_default();
    match mode.as_str() {
        "record" => record_post(gw, session, body, request_raw).await,
        "replay" => replay_post(gw, session, body, request_raw).await,
        other => (
            StatusCode::NOT_FOUND,
            format!("unknown mcp http mode {other:?} (expected record|replay)"),
        )
            .into_response(),
    }
}

/// 录制：转发上游并观测。通知/JSON 响应整体中继；SSE 响应逐事件中继配对。
async fn record_post(
    gw: Arc<Gateway>,
    session: String,
    body: serde_json::Value,
    request_raw: String,
) -> Response {
    let Some(upstream) = gw.mcp().get_upstream(&session) else {
        return (
            StatusCode::PRECONDITION_FAILED,
            format!("mcp upstream not registered for session {session}"),
        )
            .into_response();
    };
    let notification = !is_jsonrpc_request(&body);
    if !notification {
        let _ = gw.mcp().observe_http_request(&session, &request_raw);
    }

    let client = reqwest::Client::new();
    let mut forward = client
        .post(&upstream.url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    if let Some(upstream_session) = &upstream.session_id {
        forward = forward.header("mcp-session-id", upstream_session);
    }
    let upstream_response = match forward.json(&body).send().await {
        Ok(response) => response,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("mcp upstream unreachable: {e}"),
            )
                .into_response()
        }
    };
    let status = upstream_response.status();
    let content_type = upstream_response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if let Some(issued) = upstream_response
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(String::from)
    {
        gw.mcp().set_upstream_session_id(&session, issued);
    }
    let axum_status = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    if notification || !content_type.starts_with("text/event-stream") {
        let text = upstream_response.text().await.unwrap_or_default();
        if !notification {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if value.get("id").is_some() {
                    let _ = gw.mcp().observe_http_response(
                        &session,
                        &text,
                        McpHttpMeta {
                            content_type: "json".into(),
                            events: Vec::new(),
                        },
                    );
                }
            }
        }
        let mut response = (axum_status, text).into_response();
        if let Some(issued) = gw.mcp().get_upstream(&session).and_then(|u| u.session_id) {
            if let Ok(value) = HeaderValue::from_str(&issued) {
                response.headers_mut().insert("mcp-session-id", value);
            }
        }
        return response;
    }

    // SSE 响应：逐事件中继 + 逐事件观测（事件间隔即录制时延）。
    let session_header = gw.mcp().get_upstream(&session).and_then(|u| u.session_id);
    let mut response = Response::builder()
        .status(axum_status)
        .header("content-type", "text/event-stream");
    if let Some(issued) = session_header {
        if let Ok(value) = HeaderValue::from_str(&issued) {
            response = response.header("mcp-session-id", value);
        }
    }
    let relay = RelayState {
        upstream: Box::pin(upstream_response.bytes_stream()),
        buffer: String::new(),
        pending: VecDeque::new(),
        events: Vec::new(),
        last_emit_us: now_us(),
        last_data: None,
        service: gw.mcp().clone(),
        session,
    };
    let stream = futures::stream::unfold(relay, |mut state| async move {
        loop {
            if let Some(line) = state.pending.pop_front() {
                if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                    if !data.is_empty() {
                        let at_us = now_us();
                        state.events.push(McpHttpEvent {
                            data: data.to_string(),
                            delay_ms: at_us.saturating_sub(state.last_emit_us) / 1000,
                        });
                        state.last_emit_us = at_us;
                        state.last_data = Some(data.to_string());
                    }
                }
                return Some((
                    Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from(line + "\n")),
                    state,
                ));
            }
            match state.upstream.next().await {
                Some(Ok(chunk)) => {
                    state.buffer.push_str(&String::from_utf8_lossy(&chunk));
                    while let Some(pos) = state.buffer.find('\n') {
                        let line: String = state.buffer.drain(..=pos).collect();
                        state.pending.push_back(line.trim_end().to_string());
                    }
                }
                _ => {
                    // 流结束：末事件完成配对落带（response_raw 取末事件）。
                    if let Some(data) = state.last_data.take() {
                        let _ = state.service.observe_http_response(
                            &state.session,
                            &data,
                            McpHttpMeta {
                                content_type: "sse".into(),
                                events: std::mem::take(&mut state.events),
                            },
                        );
                    }
                    return None;
                }
            }
        }
    });
    response
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

/// 回放：内容寻址匹配；json 按录制时延应答，sse 逐事件按录制间隔回放。
async fn replay_post(
    gw: Arc<Gateway>,
    session: String,
    body: serde_json::Value,
    request_raw: String,
) -> Response {
    if !is_jsonrpc_request(&body) {
        return StatusCode::ACCEPTED.into_response();
    }
    let replay = match gw
        .mcp()
        .replay_call(&session, &McpReplayRequest { request_raw })
    {
        Ok(replay) => replay,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let request_id = body.get("id").cloned();
    let instant = gw.mcp().replay_timing_is_instant();

    match replay.http.as_ref() {
        Some(http) if http.content_type == "sse" && !http.events.is_empty() => {
            let queue: VecDeque<McpHttpEvent> = http.events.iter().cloned().collect();
            let stream = futures::stream::unfold(
                (queue, instant, request_id),
                |(mut queue, instant, request_id)| async move {
                    let Some(event) = queue.pop_front() else {
                        return None;
                    };
                    if !instant && event.delay_ms > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(event.delay_ms)).await;
                    }
                    let line = format!("data: {}\n\n", rewrite_id(&event.data, &request_id));
                    Some((
                        Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from(line)),
                        (queue, instant, request_id),
                    ))
                },
            );
            Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "text/event-stream")
                .body(Body::from_stream(stream))
                .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
        }
        _ => {
            let delay = if instant { 0 } else { replay.delay_ms };
            if delay > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            }
            let patched = rewrite_id(&replay.response_raw, &request_id);
            let mut response = Json(
                serde_json::from_str::<serde_json::Value>(&patched)
                    .unwrap_or(serde_json::Value::Null),
            )
            .into_response();
            // initialize 回放合成会话头（客户端后续回传，网关按 session 路由）。
            if body.get("method").and_then(|m| m.as_str()) == Some("initialize") {
                if let Ok(value) = HeaderValue::from_str(&format!("mcp-{session}")) {
                    response.headers_mut().insert("mcp-session-id", value);
                }
            }
            response
        }
    }
}

/// GET：录制透传上游 SSE 通道；回放无 server 主动消息 → 405。
async fn get_mcp_http(
    State(gw): State<Arc<Gateway>>,
    Path((mode, session)): Path<(String, String)>,
    _headers: HeaderMap,
) -> Response {
    match mode.as_str() {
        "record" => {
            let Some(upstream) = gw.mcp().get_upstream(&session) else {
                return (
                    StatusCode::PRECONDITION_FAILED,
                    format!("mcp upstream not registered for session {session}"),
                )
                    .into_response();
            };
            let client = reqwest::Client::new();
            let mut forward = client.get(&upstream.url);
            if let Some(upstream_session) = &upstream.session_id {
                forward = forward.header("mcp-session-id", upstream_session);
            }
            match forward.send().await {
                Ok(upstream_response) => {
                    let status = StatusCode::from_u16(upstream_response.status().as_u16())
                        .unwrap_or(StatusCode::BAD_GATEWAY);
                    let content_type = upstream_response
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("text/event-stream")
                        .to_string();
                    Response::builder()
                        .status(status)
                        .header("content-type", content_type)
                        .body(Body::from_stream(upstream_response.bytes_stream()))
                        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
                }
                Err(e) => (
                    StatusCode::BAD_GATEWAY,
                    format!("mcp upstream unreachable: {e}"),
                )
                    .into_response(),
            }
        }
        "replay" => StatusCode::METHOD_NOT_ALLOWED.into_response(),
        other => (
            StatusCode::NOT_FOUND,
            format!("unknown mcp http mode {other:?}"),
        )
            .into_response(),
    }
}

/// DELETE：录制转发上游会话终止并清理注册；回放直接确认。
async fn delete_mcp_http(
    State(gw): State<Arc<Gateway>>,
    Path((mode, session)): Path<(String, String)>,
) -> Response {
    match mode.as_str() {
        "record" => {
            let Some(upstream) = gw.mcp().get_upstream(&session) else {
                return (
                    StatusCode::PRECONDITION_FAILED,
                    format!("mcp upstream not registered for session {session}"),
                )
                    .into_response();
            };
            let client = reqwest::Client::new();
            let mut forward = client.delete(&upstream.url);
            if let Some(upstream_session) = &upstream.session_id {
                forward = forward.header("mcp-session-id", upstream_session);
            }
            let status = match forward.send().await {
                Ok(response) => StatusCode::from_u16(response.status().as_u16())
                    .unwrap_or(StatusCode::BAD_GATEWAY),
                Err(_) => StatusCode::BAD_GATEWAY,
            };
            gw.mcp().clear_upstream(&session);
            status.into_response()
        }
        "replay" => StatusCode::OK.into_response(),
        other => (
            StatusCode::NOT_FOUND,
            format!("unknown mcp http mode {other:?}"),
        )
            .into_response(),
    }
}

/// 控制面：上游注册 / 查询 / 清除。
pub async fn put_mcp_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(session): Path<String>,
    Json(input): Json<crate::common::contracts::mcp::McpUpstreamInput>,
) -> Response {
    if input.url.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            "upstream url must not be empty".to_string(),
        )
            .into_response();
    }
    match gw
        .mcp()
        .set_upstream(&session, input.url.trim().to_string())
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn get_mcp_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(session): Path<String>,
) -> Response {
    match gw.mcp().get_upstream(&session) {
        Some(upstream) => Json(serde_json::json!({
            "url": upstream.url,
            "upstream_session_id": upstream.session_id,
        }))
        .into_response(),
        None => (StatusCode::NOT_FOUND, format!("no upstream for {session}")).into_response(),
    }
}

pub async fn delete_mcp_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(session): Path<String>,
) -> Response {
    gw.mcp().clear_upstream(&session);
    StatusCode::NO_CONTENT.into_response()
}

use std::collections::VecDeque;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::time::{Clock, SystemClock};

use super::router::{BackendContext, GroupEntry, ShapeOverrides};
use super::{control, protocol, Gateway};

const CHAT_COMPLETIONS_PATH: &str = "/v1/chat/completions";
const MESSAGES_PATH: &str = "/v1/messages";

pub(super) fn build(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route(CHAT_COMPLETIONS_PATH, post(chat_bare))
        .route(MESSAGES_PATH, post(messages_bare))
        .route(
            &format!("/mode/{{mode}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_mode),
        )
        .route(
            &format!("/mode/record/sessions/{{session}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_mode_record_session),
        )
        .route(
            &format!("/mode/replay/sessions/{{session}}/{{instance}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_mode_replay_session_instance),
        )
        .route(
            &format!("/groups/{{group}}/{{mode}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_group),
        )
        .route(
            &format!("/groups/{{group}}/record/sessions/{{session}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_group_record_session),
        )
        .route("/healthz", get(health))
        .route(
            "/internal/policy",
            get(control::get_policy).put(control::put_policy),
        )
        .route(
            "/internal/groups",
            get(control::list_groups).post(control::create_group),
        )
        .route("/internal/groups/new", post(control::create_group))
        .route(
            "/internal/groups/{group}/policy",
            get(control::get_group_policy).put(control::put_group_policy),
        )
        .route(
            "/internal/groups/{group}/scripts",
            get(control::get_group_scripts).put(control::put_group_scripts),
        )
        .route(
            "/internal/groups/{group}/modes",
            put(control::put_group_modes),
        )
        .route("/internal/groups/{group}", delete(control::delete_group))
        .route(
            "/internal/governance",
            get(control::get_governance).put(control::put_governance),
        )
        .route("/internal/billing", get(control::get_billing))
        .route("/internal/telemetry", get(control::get_telemetry))
        .route("/internal/sessions", get(control::get_sessions))
        .route(
            "/internal/groups/{group}/scripts/{id}",
            get(control::get_group_script_detail),
        )
        .route("/internal/calibration", get(control::get_calibration))
        .route(
            "/internal/vcr/policy",
            get(control::get_vcr_policy).put(control::put_vcr_policy),
        )
        .route(
            "/internal/actrail-preference",
            get(control::get_actrail_preference).put(control::put_actrail_preference),
        )
        .route(
            "/internal/upstreams",
            get(control::list_upstreams).post(control::create_upstream),
        )
        .route(
            "/internal/upstreams/{id}",
            put(control::replace_upstream).delete(control::delete_upstream),
        )
        .route(
            "/internal/upstreams/{id}/default",
            put(control::set_default_upstream),
        )
        .route(
            "/internal/upstreams/{id}/test",
            post(control::test_upstream),
        )
        .route(
            "/internal/scripts",
            get(control::get_scripts).post(control::post_script_import),
        )
        .route("/internal/scripts/health", get(control::get_scripts_health))
        .route(
            "/internal/scripts/{id}",
            get(control::get_script_detail)
                .put(control::put_script)
                .delete(control::delete_script),
        )
        .route(
            "/internal/scripts/{id}/export",
            get(control::get_script_export),
        )
        .route(
            "/internal/scripts/{id}/tool-profile",
            get(control::get_tool_profile).put(control::put_tool_profile),
        )
        .route(
            "/internal/scripts/{id}/actrail-capture",
            post(control::post_actrail_capture),
        )
        .route(
            "/internal/scripts/{id}/profile",
            get(control::get_session_profile),
        )
        .route(
            "/internal/scripts/{id}/hook-plan",
            get(control::get_script_hook_plan)
                .put(control::put_script_hook_plan)
                .delete(control::delete_script_hook_plan),
        )
        .route("/internal/schema", get(control::get_schema))
        .route(
            "/internal/replay/sessions/{tape_id}/{instance_id}",
            delete(control::delete_replay_session),
        )
        .route("/internal/mcp/sessions", get(control::get_mcp_catalog))
        .route(
            "/internal/mcp/sessions/{session}/frames",
            post(control::post_mcp_frames),
        )
        .route(
            "/internal/mcp/sessions/{session}/call",
            post(control::post_mcp_call),
        )
        .route(
            "/internal/mcp/sessions/{session}",
            get(control::get_mcp_tape),
        )
        .route(
            "/internal/mcp/http/sessions/{session}/upstream",
            axum::routing::put(crate::mcp::http::handlers::put_mcp_upstream)
                .get(crate::mcp::http::handlers::get_mcp_upstream)
                .delete(crate::mcp::http::handlers::delete_mcp_upstream),
        )
        .merge(crate::mcp::http::routes())
        // VCR Host 前置分发：路由前拦截命中 [vcr.upstreams] 的外部流量，
        // 未命中放行 LLM 路由（layer 包裹此前注册的全部路由）
        .layer(axum::middleware::from_fn_with_state(
            gateway.clone(),
            crate::vcr::middleware::host_dispatch,
        ))
        .with_state(gateway)
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024))
}

async fn chat_bare(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    let mode = group
        .policy
        .read()
        .map(|policy| policy.mode.as_str().to_string())
        .unwrap_or_else(|_| "replay".to_string());
    handle_chat(
        &gateway,
        &group,
        &mode,
        "",
        None,
        headers,
        body,
        Some(addr.ip()),
    )
    .await
}

async fn messages_bare(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    let mode = group
        .policy
        .read()
        .map(|policy| policy.mode.as_str().to_string())
        .unwrap_or_else(|_| "replay".to_string());
    handle_anthropic_messages(
        &gateway,
        &group,
        &mode,
        "",
        None,
        headers,
        body,
        Some(addr.ip()),
    )
    .await
}

async fn chat_mode(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Path(mode): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    handle_chat(
        &gateway,
        &group,
        &mode,
        "",
        None,
        headers,
        body,
        Some(addr.ip()),
    )
    .await
}

async fn chat_mode_record_session(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Path(session): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    handle_chat(
        &gateway,
        &group,
        "record",
        "",
        Some(session),
        headers,
        body,
        Some(addr.ip()),
    )
    .await
}

async fn chat_mode_replay_session_instance(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Path((session, instance)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    handle_replay_locked(
        &gateway,
        &group,
        &session,
        &instance,
        headers,
        body,
        Some(addr.ip()),
    )
    .await
}

async fn chat_group(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Path((group_id, mode)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    match gateway.router.get(&group_id) {
        Some(group) => {
            handle_chat(
                &gateway,
                &group,
                &mode,
                &group_id,
                None,
                headers,
                body,
                Some(addr.ip()),
            )
            .await
        }
        None => (StatusCode::NOT_FOUND, format!("group {group_id} not found")).into_response(),
    }
}

async fn chat_group_record_session(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Path((group_id, session)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    match gateway.router.get(&group_id) {
        Some(group) => {
            handle_chat(
                &gateway,
                &group,
                "record",
                &group_id,
                Some(session),
                headers,
                body,
                Some(addr.ip()),
            )
            .await
        }
        None => (StatusCode::NOT_FOUND, format!("group {group_id} not found")).into_response(),
    }
}

struct PreparedRequest {
    request: LlmRequest,
    context: BackendContext,
    group_label: String,
}

async fn handle_chat(
    gateway: &Arc<Gateway>,
    group: &Arc<GroupEntry>,
    mode: &str,
    group_id: &str,
    session: Option<String>,
    headers: HeaderMap,
    body: serde_json::Value,
    client_ip: Option<std::net::IpAddr>,
) -> Response {
    if !group.mode_enabled(mode) {
        return (
            StatusCode::NOT_FOUND,
            format!("mode {mode} disabled for group {}", group.id),
        )
            .into_response();
    }
    let prepared =
        match prepare_request(gateway, mode, group_id, session, &headers, &body, client_ip) {
            Ok(prepared) => prepared,
            Err(response) => return response,
        };
    gateway.telemetry.emit(
        "edge.request",
        &prepared.group_label,
        &prepared.context.session_id,
        &prepared.context.request_id,
        serde_json::json!({ "mode": mode }),
    );
    let backend = match gateway.router.backend(group, mode) {
        Ok(backend) => backend,
        Err(error) => return (StatusCode::NOT_FOUND, error.to_string()).into_response(),
    };
    match backend
        .stream(prepared.context.clone(), prepared.request, body)
        .await
    {
        Ok(stream) => protocol::sse::to_sse_response(stream.events).into_response(),
        Err(error) => stream_error(gateway, &prepared.group_label, &prepared.context, error),
    }
}

/// 回放锁带路由：磁带 + 实例 ID 显式指定，游标按序匹配。
async fn handle_replay_locked(
    gateway: &Arc<Gateway>,
    group: &Arc<GroupEntry>,
    tape_id: &str,
    instance_id: &str,
    headers: HeaderMap,
    body: serde_json::Value,
    client_ip: Option<std::net::IpAddr>,
) -> Response {
    if !group.mode_enabled("replay") {
        return (
            StatusCode::NOT_FOUND,
            format!("mode replay disabled for group {}", group.id),
        )
            .into_response();
    }
    for id in [tape_id, instance_id] {
        if let Err(error) = crate::common::helpers::validate_id(id) {
            return (StatusCode::BAD_REQUEST, error.to_string()).into_response();
        }
    }
    let mut prepared =
        match prepare_request(gateway, "replay", "", None, &headers, &body, client_ip) {
            Ok(prepared) => prepared,
            Err(response) => return response,
        };
    prepared.context.replay_lock = Some(super::router::ReplayLock {
        tape_id: tape_id.to_string(),
        instance_id: instance_id.to_string(),
    });
    gateway.telemetry.emit(
        "edge.request",
        &prepared.group_label,
        &prepared.context.session_id,
        &prepared.context.request_id,
        serde_json::json!({
            "mode": "replay",
            "replay_lock": { "tape": tape_id, "instance": instance_id },
        }),
    );
    let backend = match gateway.router.backend(group, "replay") {
        Ok(backend) => backend,
        Err(error) => return (StatusCode::NOT_FOUND, error.to_string()).into_response(),
    };
    match backend
        .stream(prepared.context.clone(), prepared.request, body)
        .await
    {
        Ok(stream) => protocol::sse::to_sse_response(stream.events).into_response(),
        Err(error) => stream_error(gateway, &prepared.group_label, &prepared.context, error),
    }
}

async fn handle_anthropic_messages(
    gateway: &Arc<Gateway>,
    group: &Arc<GroupEntry>,
    mode: &str,
    group_id: &str,
    session: Option<String>,
    headers: HeaderMap,
    body: serde_json::Value,
    client_ip: Option<std::net::IpAddr>,
) -> Response {
    if !group.mode_enabled(mode) {
        return (
            StatusCode::NOT_FOUND,
            format!("mode {mode} disabled for group {}", group.id),
        )
            .into_response();
    }
    let stream_requested = body["stream"].as_bool().unwrap_or(false);
    let openai_body = match protocol::anthropic::request_to_openai(&body) {
        Ok(value) => value,
        Err(error) => return anthropic_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let prepared = match prepare_request(
        gateway,
        mode,
        group_id,
        session,
        &headers,
        &openai_body,
        client_ip,
    ) {
        Ok(prepared) => prepared,
        Err(response) => return response,
    };
    gateway.telemetry.emit(
        "edge.request",
        &prepared.group_label,
        &prepared.context.session_id,
        &prepared.context.request_id,
        serde_json::json!({ "mode": mode, "protocol": "anthropic-messages" }),
    );
    let backend = match gateway.router.backend(group, mode) {
        Ok(backend) => backend,
        Err(error) => return anthropic_error(StatusCode::NOT_FOUND, error.to_string()),
    };
    match backend
        .stream(prepared.context.clone(), prepared.request, openai_body)
        .await
    {
        Ok(stream) => anthropic_response(stream.events, stream_requested).await,
        Err(error) => anthropic_error(StatusCode::BAD_GATEWAY, format!("upstream error: {error}")),
    }
}

async fn anthropic_response(
    events: futures::stream::BoxStream<
        'static,
        crate::common::helpers::error::Result<crate::common::contracts::protocol::SseEvent>,
    >,
    stream_requested: bool,
) -> Response {
    if stream_requested {
        let events = anthropic_sse_from_openai(events);
        return protocol::sse::to_sse_response(events).into_response();
    }
    // 非流式：收集 OpenAI SSE 后组装 Anthropic JSON message。
    let mut builder = protocol::anthropic::AnthropicSseBuilder::new();
    let mut stream = events;
    let mut first_error: Option<String> = None;
    while let Some(item) = futures::StreamExt::next(&mut stream).await {
        match item {
            Ok(event) => {
                if event.data.trim() == "[DONE]" {
                    builder.finish_events();
                } else {
                    builder.on_openai_data(&event.data);
                }
            }
            Err(error) => {
                first_error = Some(error.to_string());
                break;
            }
        }
    }
    if let Some(message) = first_error {
        return anthropic_error(StatusCode::BAD_GATEWAY, message);
    }
    if !builder.is_finished() {
        builder.finish_events();
    }
    Json(builder.to_json_message()).into_response()
}

fn anthropic_sse_from_openai(
    stream: futures::stream::BoxStream<
        'static,
        crate::common::helpers::error::Result<crate::common::contracts::protocol::SseEvent>,
    >,
) -> impl Stream<
    Item = crate::common::helpers::error::Result<crate::common::contracts::protocol::SseEvent>,
> + Send
       + 'static {
    futures::stream::unfold(
        (
            stream,
            protocol::anthropic::AnthropicSseBuilder::new(),
            VecDeque::<crate::common::contracts::protocol::SseEvent>::new(),
        ),
        |(mut stream, mut builder, mut queue)| async move {
            loop {
                if let Some(event) = queue.pop_front() {
                    return Some((Ok(event), (stream, builder, queue)));
                }
                match stream.next().await {
                    Some(Ok(event)) => {
                        let produced = if event.data.trim() == "[DONE]" {
                            builder.finish_events()
                        } else {
                            builder.on_openai_data(&event.data)
                        };
                        queue.extend(produced);
                    }
                    Some(Err(error)) => return Some((Err(error), (stream, builder, queue))),
                    None => {
                        if !builder.is_finished() {
                            queue.extend(builder.finish_events());
                            if !queue.is_empty() {
                                continue;
                            }
                        }
                        return None;
                    }
                }
            }
        },
    )
}

fn anthropic_error(status: StatusCode, message: String) -> Response {
    (
        status,
        Json(serde_json::json!({
            "type": "error",
            "error": { "type": "api_error", "message": message },
        })),
    )
        .into_response()
}

fn prepare_request(
    gateway: &Gateway,
    mode: &str,
    group_id: &str,
    session: Option<String>,
    headers: &HeaderMap,
    body: &serde_json::Value,
    client_ip: Option<std::net::IpAddr>,
) -> std::result::Result<PreparedRequest, Response> {
    let request = serde_json::from_value(body.clone()).map_err(|error| {
        (StatusCode::BAD_REQUEST, format!("invalid request: {error}")).into_response()
    })?;
    gateway
        .auth
        .check(headers)
        .map_err(|error| (StatusCode::UNAUTHORIZED, error.to_string()).into_response())?;
    let session_id = session
        .or_else(|| header_value(headers, "x-session-id"))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    crate::common::helpers::validate_id(&session_id)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()).into_response())?;
    let request_id = uuid::Uuid::new_v4().to_string();
    let context = BackendContext {
        session_id,
        request_id,
        shape: ShapeOverrides {
            ttft_ms: header_u32(headers, "x-mockllm-ttft-ms"),
            tpot_ms: header_u32(headers, "x-mockllm-tpot-ms"),
        },
        group: group_id.to_string(),
        force_recording: mode == "record",
        force_probe: mode == "replay-proxy",
        received_us: SystemClock.now_us(),
        replay_lock: None,
        client_ip,
    };
    Ok(PreparedRequest {
        request,
        context,
        group_label: if group_id.is_empty() {
            "default".to_string()
        } else {
            group_id.to_string()
        },
    })
}

fn stream_error(
    gateway: &Gateway,
    group_label: &str,
    context: &BackendContext,
    error: crate::common::helpers::error::Error,
) -> Response {
    gateway.telemetry.emit(
        "edge.error",
        group_label,
        &context.session_id,
        &context.request_id,
        serde_json::json!({ "error": error.to_string() }),
    );
    match error {
        crate::common::helpers::error::Error::Invalid(message) => {
            (StatusCode::BAD_REQUEST, message).into_response()
        }
        other => (StatusCode::BAD_GATEWAY, other.to_string()).into_response(),
    }
}

fn header_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

fn header_u32(headers: &HeaderMap, name: &str) -> Option<u32> {
    header_value(headers, name).and_then(|value| value.parse().ok())
}

async fn health() -> &'static str {
    "ok"
}

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::time::{Clock, SystemClock};

use super::router::{BackendContext, GroupEntry, ShapeOverrides};
use super::{control, protocol, Gateway};

const CHAT_COMPLETIONS_PATH: &str = "/v1/chat/completions";

pub(super) fn build(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route(CHAT_COMPLETIONS_PATH, post(chat_bare))
        .route(
            &format!("/mode/{{mode}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_mode),
        )
        .route(
            &format!("/mode/record/sessions/{{session}}{CHAT_COMPLETIONS_PATH}"),
            post(chat_mode_record_session),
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
        .route("/internal/calibration", get(control::get_calibration))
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
            "/internal/scripts/{id}/hook-plan",
            get(control::get_script_hook_plan)
                .put(control::put_script_hook_plan)
                .delete(control::delete_script_hook_plan),
        )
        .route("/internal/schema", get(control::get_schema))
        .with_state(gateway)
}

async fn chat_bare(
    State(gateway): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    let mode = group
        .policy
        .read()
        .map(|policy| policy.mode.as_str().to_string())
        .unwrap_or_else(|_| "replay".to_string());
    handle_chat(&gateway, &group, &mode, "", None, headers, body).await
}

async fn chat_mode(
    State(gateway): State<Arc<Gateway>>,
    Path(mode): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    handle_chat(&gateway, &group, &mode, "", None, headers, body).await
}

async fn chat_mode_record_session(
    State(gateway): State<Arc<Gateway>>,
    Path(session): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let group = gateway.router.default_entry();
    handle_chat(&gateway, &group, "record", "", Some(session), headers, body).await
}

async fn chat_group(
    State(gateway): State<Arc<Gateway>>,
    Path((group_id, mode)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    match gateway.router.get(&group_id) {
        Some(group) => handle_chat(&gateway, &group, &mode, &group_id, None, headers, body).await,
        None => (StatusCode::NOT_FOUND, format!("group {group_id} not found")).into_response(),
    }
}

async fn chat_group_record_session(
    State(gateway): State<Arc<Gateway>>,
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
) -> Response {
    if !group.mode_enabled(mode) {
        return (
            StatusCode::NOT_FOUND,
            format!("mode {mode} disabled for group {}", group.id),
        )
            .into_response();
    }
    let prepared = match prepare_request(gateway, mode, group_id, session, &headers, &body) {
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

fn prepare_request(
    gateway: &Gateway,
    mode: &str,
    group_id: &str,
    session: Option<String>,
    headers: &HeaderMap,
    body: &serde_json::Value,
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

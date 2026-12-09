//! 资产画像、工具 sidecar 与真实 AcTrail 捕获处理。
use crate::{
    common::{
        contracts::profile::ToolSidecar,
        helpers::{
            error::Error,
            time::{Clock, SystemClock},
        },
    },
    gateway::Gateway,
    profile::build_profile,
    recorder::actrail::capture_sidecar,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

pub(in crate::gateway::control) const SIDECAR_TOOL: &str = "tool-profile";

/// AcTrail 行为时间片归档：外部编排完成后 PUT 进磁带 sidecar。
pub async fn put_tool_profile(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(summary): Json<ToolSidecar>,
) -> Response {
    if gw.script_control().get_script_snapshot(&id).is_err() {
        return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response();
    }
    let value = match serde_json::to_value(&summary) {
        Ok(value) => value,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match gw.script_control().put_sidecar(&id, SIDECAR_TOOL, &value) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// 读取磁带的 AcTrail 行为 sidecar（缺失为 null）。
pub async fn get_tool_profile(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    let profile = gw
        .script_control()
        .get_sidecar(&id, SIDECAR_TOOL)
        .ok()
        .flatten();
    Json(serde_json::json!({ "profile": profile })).into_response()
}

/// 会话负载画像：磁带 LLM 节点 + AcTrail sidecar 合并分析。
pub async fn get_session_profile(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    let snapshot = match gw.script_control().get_script_snapshot(&id) {
        Ok(snapshot) => snapshot,
        Err(_) => return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response(),
    };
    let tool = gw
        .script_control()
        .get_sidecar(&id, SIDECAR_TOOL)
        .ok()
        .flatten()
        .and_then(|value| serde_json::from_value::<ToolSidecar>(value).ok());
    Json(build_profile(&snapshot.script, tool.as_ref())).into_response()
}

#[derive(serde::Deserialize)]
pub struct ActrailCaptureRequest {
    #[serde(default)]
    pub trace_name: Option<String>,
}

/// 行为捕获：从 actrailweb 拉取 trace，转换为 sidecar 归档进磁带。
pub async fn post_actrail_capture(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(req): Json<ActrailCaptureRequest>,
) -> Response {
    let snapshot = match gw.script_control().get_script_snapshot(&id) {
        Ok(snapshot) => snapshot,
        Err(_) => return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response(),
    };
    let client = gw.actrail_capture();
    if !client.configured() {
        return (
            StatusCode::PRECONDITION_FAILED,
            "actrail capture not configured (recorder.actrail.capture.api_url empty)".to_string(),
        )
            .into_response();
    }
    let trace_name = req.trace_name.clone().unwrap_or_else(|| id.clone());
    let sidecar = match capture_sidecar(
        client,
        "record",
        &trace_name,
        &snapshot.script,
        SystemClock.now_us(),
    )
    .await
    {
        Ok(sidecar) => sidecar,
        Err(Error::NotFound(message)) => return (StatusCode::NOT_FOUND, message).into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    };
    let summary = serde_json::json!({
        "mode": sidecar.mode,
        "trace_id": sidecar.trace_id,
        "trace_name": trace_name,
        "sidecar": SIDECAR_TOOL,
        "tool_spans": sidecar.tool_spans.len(),
        "agent_spans": sidecar.agent_spans.len(),
        "llm_spans": sidecar.llm_spans.len(),
        "session_span_us": sidecar.session_span_us,
    });
    let value = match serde_json::to_value(&sidecar) {
        Ok(value) => value,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match gw.script_control().put_sidecar(&id, SIDECAR_TOOL, &value) {
        Ok(()) => Json(summary).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

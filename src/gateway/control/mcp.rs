//! MCP 网关控制面：帧上报（录制）与调用匹配（回放）。

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::common::contracts::mcp::{McpFrameBatch, McpReplayRequest};

use super::super::Gateway;

/// 录制帧上报：shim 直通观测到的 JSON-RPC 帧（按 id 配对落带）。
pub async fn post_mcp_frames(
    State(gw): State<Arc<Gateway>>,
    Path(session_id): Path<String>,
    Json(batch): Json<McpFrameBatch>,
) -> Response {
    match gw.mcp().ingest_frames(&session_id, &batch) {
        Ok(completed) => Json(serde_json::json!({ "completed_calls": completed })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// 回放调用：内容寻址匹配，返回响应原文与录制时延。
pub async fn post_mcp_call(
    State(gw): State<Arc<Gateway>>,
    Path(session_id): Path<String>,
    Json(request): Json<McpReplayRequest>,
) -> Response {
    match gw.mcp().replay_call(&session_id, &request) {
        Ok(replay) => Json(replay).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// MCP 磁带快照：meta + 全部调用记录（诊断 / 后续 UI 数据源）。
pub async fn get_mcp_tape(
    State(gw): State<Arc<Gateway>>,
    Path(session_id): Path<String>,
) -> Response {
    match gw.mcp().store().tape_snapshot(&session_id) {
        Ok((meta, calls)) => Json(serde_json::json!({
            "meta": meta,
            "calls": calls,
        }))
        .into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

/// MCP 目录查询契约；不以空列表伪装尚未提供的枚举能力。
pub async fn get_mcp_catalog() -> Response {
    Json(serde_json::json!({"status": "unsupported"})).into_response()
}

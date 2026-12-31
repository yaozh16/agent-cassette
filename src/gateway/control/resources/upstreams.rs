//! 上游连接管理 HTTP 入口。
use crate::{gateway::Gateway, upstream::UpstreamInput};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

pub async fn list_upstreams(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.account_control().list_upstreams().await {
        Ok(upstreams) => Json(upstreams).into_response(),
        Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response(),
    }
}

pub async fn create_upstream(
    State(gw): State<Arc<Gateway>>,
    Json(input): Json<UpstreamInput>,
) -> Response {
    match gw.account_control().register_upstream(input).await {
        Ok(upstream) => (StatusCode::CREATED, Json(upstream)).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn replace_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(input): Json<UpstreamInput>,
) -> Response {
    match gw.account_control().replace_upstream(&id, input).await {
        Ok(upstream) => Json(upstream).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn delete_upstream(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.account_control().remove_upstream(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn set_default_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.account_control().set_default_upstream(&id).await {
        Ok(upstream) => Json(upstream).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn test_upstream(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.account_control().test_upstream(&id).await {
        Ok(report) => Json(report).into_response(),
        Err(error) => (StatusCode::BAD_GATEWAY, error.to_string()).into_response(),
    }
}

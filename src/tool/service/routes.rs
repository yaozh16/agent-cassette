//! 将会话、trace 与运行操作挂载到核心网关。
use super::super::{contracts::Execution, driver, protocol, trace::Store};
use super::session::{Service, Spec};
use crate::{common::helpers::error::Error, gateway::auth::Auth};
use axum::{
    body::Bytes,
    extract::{OriginalUri, Path, State},
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{any, delete, get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;
#[derive(Clone)]
struct Api {
    service: Arc<Service>,
    auth: Arc<dyn Auth>,
}
struct Failure(Error);
impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self(e)
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let status = match self.0 {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Conflict(_) => StatusCode::CONFLICT,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::Provider(_) => StatusCode::BAD_GATEWAY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(json!({"error":self.0.to_string()}))).into_response()
    }
}
type Reply = Result<Json<Value>, Failure>;
pub(crate) fn router(
    store: Store,
    exec: Vec<Arc<dyn Execution>>,
    auth: Arc<dyn Auth>,
    telemetry: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
) -> Router {
    Router::new()
        .route("/internal/tool/sessions", post(open))
        .route("/internal/tool/sessions/{id}", delete(close))
        .route("/internal/tool/traces", get(catalog))
        .route("/internal/tool/traces/{id}", get(trace))
        .route("/internal/tool/runs", post(run))
        .route("/internal/tool/runs/{id}", get(status).delete(cancel))
        .route("/tool/{id}/{*path}", any(call))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(Api {
            service: Arc::new(Service::new(store, exec, telemetry)),
            auth,
        })
}
async fn open(State(api): State<Api>, Json(spec): Json<Spec>) -> Reply {
    let recording = matches!(spec, Spec::Record);
    let id = api.service.open(spec).await?;
    Ok(Json(
        json!({"id":id,"endpoint":format!("/tool/{id}"),"trace_id":recording.then_some(id)}),
    ))
}
async fn close(State(api): State<Api>, Path(id): Path<Uuid>) -> Reply {
    api.service.close(id).await?;
    Ok(Json(json!({"id":id})))
}
/// 目录能力由后端声明，与单条轨迹检索独立。
async fn catalog() -> Json<Value> {
    Json(json!({"status": "unsupported"}))
}
async fn trace(State(api): State<Api>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(json!(api.service.metadata(id).await?)))
}
async fn run(State(api): State<Api>, Json(spec): Json<driver::Spec>) -> Reply {
    let id = api.service.run(spec).await?;
    Ok(Json(json!({"id":id})))
}
async fn status(State(api): State<Api>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(json!(api.service.status(id, false)?)))
}
async fn cancel(State(api): State<Api>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(json!(api.service.status(id, true)?)))
}
async fn call(
    State(api): State<Api>,
    Path((id, _)): Path<(Uuid, String)>,
    OriginalUri(uri): OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Failure> {
    api.auth.check(&headers)?;
    let path = uri
        .path_and_query()
        .and_then(|p| p.as_str().strip_prefix(&format!("/tool/{id}")))
        .ok_or_else(|| Error::Invalid("invalid endpoint binding".into()))?;
    let uri = path
        .parse::<Uri>()
        .map_err(|_| Error::Invalid("invalid sandbox URI".into()))?;
    let request = protocol::request(method, &uri, &headers, body)?;
    Ok(protocol::response(api.service.call(id, request).await?)?)
}

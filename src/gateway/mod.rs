//! 统一接入网关。

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::serve::ListenerExt;
use axum::{Json, Router};
use tokio::net::TcpListener;

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::error::Result;

pub mod auth;
pub mod config;
pub mod control;
pub mod protocol;
pub mod router;
pub mod telemetry;
pub mod transport;

pub use config::GatewayConfig;
pub use router::{BackendContext, BackendStream, LlmBackend, ModeRouter};

pub struct Gateway {
    router: Arc<ModeRouter>,
    auth: Arc<dyn auth::Auth>,
    telemetry: Arc<telemetry::EdgeTelemetry>,
    listen: String,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
}

impl Gateway {
    pub fn new(
        cfg: &GatewayConfig,
        router: Arc<ModeRouter>,
        auth: Arc<dyn auth::Auth>,
        telemetry: Arc<telemetry::EdgeTelemetry>,
    ) -> Self {
        Self {
            router,
            auth,
            telemetry,
            listen: cfg.transport.listen_addr.clone(),
            tls_cert: cfg.transport.tls_cert.clone(),
            tls_key: cfg.transport.tls_key.clone(),
        }
    }

    pub fn router(&self) -> &Arc<ModeRouter> {
        &self.router
    }

    pub async fn serve(self: Arc<Self>) -> Result<()> {
        let app = Router::new()
            .route("/v1/chat/completions", post(chat))
            .route("/healthz", get(health))
            .route(
                "/internal/policy",
                get(control::get_policy).put(control::put_policy),
            )
            .route("/internal/calibration", get(control::get_calibration))
            .with_state(Arc::clone(&self));
        let listener = TcpListener::bind(&self.listen).await?;
        tracing::info!(addr = %self.listen, "gateway listening");
        match (&self.tls_cert, &self.tls_key) {
            (Some(cert), Some(key)) => transport::https::serve_tls(listener, app, cert, key).await,
            _ => {
                let listener = listener.tap_io(|tcp| {
                    let _ = tcp.set_nodelay(true);
                });
                axum::serve(listener, app).await.map_err(|e| {
                    crate::common::helpers::error::Error::Internal(format!("serve: {e}"))
                })
            }
        }
    }
}

async fn chat(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let req: LlmRequest = match serde_json::from_value(body.clone()) {
        Ok(r) => r,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("invalid request: {e}")).into_response()
        }
    };
    if let Err(e) = gw.auth.check(&headers) {
        return (StatusCode::UNAUTHORIZED, e.to_string()).into_response();
    }
    let session_id = headers
        .get("x-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let request_id = uuid::Uuid::new_v4().to_string();
    let ctx = BackendContext {
        session_id: session_id.clone(),
        request_id: request_id.clone(),
        shape: router::ShapeOverrides {
            ttft_ms: header_u32(&headers, "x-mockllm-ttft-ms"),
            tpot_ms: header_u32(&headers, "x-mockllm-tpot-ms"),
        },
    };
    gw.telemetry.emit(
        "edge.request",
        &session_id,
        &request_id,
        serde_json::json!({ "mode": format!("{:?}", gw.router.mode()) }),
    );

    match gw.router.route(ctx.clone(), req, body).await {
        Ok(stream) => protocol::sse::to_sse_response(stream.events).into_response(),
        Err(e) => {
            gw.telemetry.emit(
                "edge.error",
                &session_id,
                &request_id,
                serde_json::json!({ "error": e.to_string() }),
            );
            (StatusCode::BAD_GATEWAY, e.to_string()).into_response()
        }
    }
}

fn header_u32(headers: &HeaderMap, name: &str) -> Option<u32> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
}

async fn health() -> &'static str {
    "ok"
}

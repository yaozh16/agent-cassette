//! 统一接入网关。

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::serve::ListenerExt;
use axum::{Json, Router};
use tokio::net::TcpListener;

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::error::Result;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::control::group::GroupControl;
use crate::control::script::ScriptControl;
use crate::control::state::ControlStateHandle;
use crate::proxy::Governance;
use crate::telemetry::Ingestor;

pub mod auth;
pub mod config;
pub mod control;
pub mod protocol;
pub mod router;
pub mod telemetry;
pub mod transport;

pub use config::GatewayConfig;
pub use router::{BackendContext, BackendStream, GroupEntry, GroupRouter, LlmBackend};

/// 协议后缀：属协议层（当前仅 OpenAI chat completions），后续按协议扩展。
const CHAT_COMPLETIONS_PATH: &str = "/v1/chat/completions";

pub struct Gateway {
    router: Arc<GroupRouter>,
    groups: Arc<GroupControl>,
    auth: Arc<dyn auth::Auth>,
    telemetry: Arc<telemetry::EdgeTelemetry>,
    governance: Arc<dyn Governance>,
    telemetry_reader: Arc<Ingestor>,
    script_control: Arc<ScriptControl>,
    state: Arc<ControlStateHandle>,
    listen: String,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
}

pub struct GatewayServer {
    app: Router,
    listener: TcpListener,
    endpoint: String,
    tls_acceptor: Option<tokio_rustls::TlsAcceptor>,
}

impl GatewayServer {
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub async fn serve(self) -> Result<()> {
        match self.tls_acceptor {
            Some(acceptor) => transport::https::serve_tls(self.listener, self.app, acceptor).await,
            None => {
                let listener = self.listener.tap_io(|tcp| {
                    let _ = tcp.set_nodelay(true);
                });
                axum::serve(listener, self.app).await.map_err(|e| {
                    crate::common::helpers::error::Error::Internal(format!("serve: {e}"))
                })
            }
        }
    }
}

impl Gateway {
    pub fn new(
        cfg: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn auth::Auth>,
        telemetry: Arc<telemetry::EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
    ) -> Self {
        Self::new_with_tls_paths(
            cfg,
            router,
            groups,
            auth,
            telemetry,
            governance,
            telemetry_reader,
            script_control,
            state,
            cfg.transport.tls_cert.clone(),
            cfg.transport.tls_key.clone(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_in(
        cfg: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn auth::Auth>,
        telemetry: Arc<telemetry::EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Self {
        let (tls_cert, tls_key) = cfg.transport.resolve_tls_paths(directory);
        Self::new_with_tls_paths(
            cfg,
            router,
            groups,
            auth,
            telemetry,
            governance,
            telemetry_reader,
            script_control,
            state,
            tls_cert,
            tls_key,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_tls_paths(
        cfg: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn auth::Auth>,
        telemetry: Arc<telemetry::EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
        tls_cert: Option<PathBuf>,
        tls_key: Option<PathBuf>,
    ) -> Self {
        Self {
            router,
            groups,
            auth,
            telemetry,
            governance,
            telemetry_reader,
            script_control,
            state,
            listen: cfg.transport.effective_listen_addr(),
            tls_cert,
            tls_key,
        }
    }

    pub fn router(&self) -> &Arc<GroupRouter> {
        &self.router
    }

    pub fn groups(&self) -> &Arc<GroupControl> {
        &self.groups
    }

    pub fn governance(&self) -> &Arc<dyn Governance> {
        &self.governance
    }

    pub fn telemetry_reader(&self) -> &Arc<Ingestor> {
        &self.telemetry_reader
    }

    pub fn script_control(&self) -> &Arc<ScriptControl> {
        &self.script_control
    }

    pub fn state(&self) -> &Arc<ControlStateHandle> {
        &self.state
    }

    pub async fn bind(self: Arc<Self>) -> Result<GatewayServer> {
        let app = Router::new()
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
                "/internal/scripts",
                get(control::get_scripts).post(control::post_script_import),
            )
            .route(
                "/internal/scripts/{id}",
                get(control::get_script_detail).delete(control::delete_script),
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
            .with_state(Arc::clone(&self));
        let listener = TcpListener::bind(&self.listen).await?;
        let address = display_address(listener.local_addr()?);
        let tls_acceptor = match (&self.tls_cert, &self.tls_key) {
            (Some(cert), Some(key)) => Some(transport::https::load_acceptor(cert, key)?),
            _ => None,
        };
        let scheme = if tls_acceptor.is_some() {
            "https"
        } else {
            "http"
        };
        let endpoint = format!("{scheme}://{address}");
        tracing::info!(url = %endpoint, "gateway listening");
        Ok(GatewayServer {
            app,
            listener,
            endpoint,
            tls_acceptor,
        })
    }
}

fn display_address(address: std::net::SocketAddr) -> std::net::SocketAddr {
    if !address.ip().is_unspecified() {
        return address;
    }
    let ip = if address.is_ipv6() {
        std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
    } else {
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
    };
    std::net::SocketAddr::new(ip, address.port())
}

/// 默认组 + 策略默认模式（旧裸路径兼容别名）。
async fn chat_bare(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let entry = gw.router.default_entry();
    let mode = entry
        .policy
        .read()
        .map(|p| p.mode.as_str().to_string())
        .unwrap_or_else(|_| "replay".to_string());
    handle_chat(&gw, &entry, &mode, "", None, headers, body).await
}

/// 默认组显式模式路径：/mode/<mode>/v1/chat/completions
async fn chat_mode(
    State(gw): State<Arc<Gateway>>,
    Path(mode): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let entry = gw.router.default_entry();
    handle_chat(&gw, &entry, &mode, "", None, headers, body).await
}

/// 默认组录制带 session：/mode/record/sessions/<session>/v1/chat/completions
/// session 决定录制剧本 id（懒创建）；仅录制模式需要 session。
async fn chat_mode_record_session(
    State(gw): State<Arc<Gateway>>,
    Path(session): Path<String>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let entry = gw.router.default_entry();
    handle_chat(&gw, &entry, "record", "", Some(session), headers, body).await
}

/// 服务组模式路径：/groups/<group>/<mode>/v1/chat/completions
async fn chat_group(
    State(gw): State<Arc<Gateway>>,
    Path((group, mode)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    match gw.router.get(&group) {
        Some(entry) => handle_chat(&gw, &entry, &mode, &group, None, headers, body).await,
        None => (StatusCode::NOT_FOUND, format!("group {group} not found")).into_response(),
    }
}

/// 服务组录制带 session：/groups/<group>/record/sessions/<session>/v1/chat/completions
async fn chat_group_record_session(
    State(gw): State<Arc<Gateway>>,
    Path((group, session)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    match gw.router.get(&group) {
        Some(entry) => {
            handle_chat(&gw, &entry, "record", &group, Some(session), headers, body).await
        }
        None => (StatusCode::NOT_FOUND, format!("group {group} not found")).into_response(),
    }
}

async fn handle_chat(
    gw: &Arc<Gateway>,
    entry: &Arc<GroupEntry>,
    mode: &str,
    group: &str,
    session_override: Option<String>,
    headers: HeaderMap,
    body: serde_json::Value,
) -> Response {
    if !entry.mode_enabled(mode) {
        return (
            StatusCode::NOT_FOUND,
            format!("mode {mode} disabled for group {}", entry.id),
        )
            .into_response();
    }
    let req: LlmRequest = match serde_json::from_value(body.clone()) {
        Ok(r) => r,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("invalid request: {e}")).into_response()
        }
    };
    if let Err(e) = gw.auth.check(&headers) {
        return (StatusCode::UNAUTHORIZED, e.to_string()).into_response();
    }
    let session_id = session_override
        .or_else(|| {
            headers
                .get("x-session-id")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = crate::common::helpers::validate_id(&session_id) {
        return (StatusCode::BAD_REQUEST, e.to_string()).into_response();
    }
    let request_id = uuid::Uuid::new_v4().to_string();
    let received_us = SystemClock.now_us();
    let ctx = BackendContext {
        session_id: session_id.clone(),
        request_id: request_id.clone(),
        shape: router::ShapeOverrides {
            ttft_ms: header_u32(&headers, "x-mockllm-ttft-ms"),
            tpot_ms: header_u32(&headers, "x-mockllm-tpot-ms"),
        },
        group: group.to_string(),
        force_recording: mode == "record",
        force_probe: mode == "replay-proxy",
        received_us,
    };
    let group_label = if group.is_empty() { "default" } else { group };
    gw.telemetry.emit(
        "edge.request",
        group_label,
        &session_id,
        &request_id,
        serde_json::json!({ "mode": mode }),
    );

    let backend = match gw.router.backend(entry, mode) {
        Ok(b) => b,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };
    match backend.stream(ctx.clone(), req, body).await {
        Ok(stream) => protocol::sse::to_sse_response(stream.events).into_response(),
        Err(e) => {
            gw.telemetry.emit(
                "edge.error",
                group_label,
                &session_id,
                &request_id,
                serde_json::json!({ "error": e.to_string() }),
            );
            match e {
                crate::common::helpers::error::Error::Invalid(msg) => {
                    (StatusCode::BAD_REQUEST, msg).into_response()
                }
                other => (StatusCode::BAD_GATEWAY, other.to_string()).into_response(),
            }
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

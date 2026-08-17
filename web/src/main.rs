//! AgentCassette 管理前端（独立二进制，可选部署）。
//!
//! 职责：托管 React 构建产物（web/dist），并把同源 /api 代理到核心控制面 API。
//! 环境变量：
//! - AGENT_CASSETTE_API：核心服务控制面地址（默认 http://127.0.0.1:8080）
//! - AGENT_CASSETTE_WEB_DIST：静态产物目录（默认 web/dist）

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{OriginalUri, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::Router;
use reqwest::Client;
use tower_http::services::ServeDir;

struct AppState {
    api_base: String,
    client: Client,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let api_base =
        std::env::var("AGENT_CASSETTE_API").unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());
    let static_dir =
        std::env::var("AGENT_CASSETTE_WEB_DIST").unwrap_or_else(|_| "web/dist".to_string());
    let state = Arc::new(AppState {
        api_base,
        client: Client::new(),
    });

    let app = Router::new()
        .route("/api/{*path}", any(api_proxy))
        .route("/healthz", get(|| async { "ok" }))
        .fallback_service(ServeDir::new(&static_dir))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8081")
        .await
        .unwrap();
    tracing::info!("web ui listening on http://127.0.0.1:8081");
    axum::serve(listener, app).await.unwrap();
}

/// 同源代理：把 /api/* 转发到核心控制面，保持方法、查询串与请求体。
async fn api_proxy(
    State(state): State<Arc<AppState>>,
    method: Method,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let path_and_query = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/");
    let upstream_path = path_and_query
        .strip_prefix("/api")
        .unwrap_or(path_and_query);
    let url = format!("{}{}", state.api_base, upstream_path);
    let mut req = state.client.request(method, &url);
    for (name, value) in headers.iter() {
        if name == header::HOST || name == header::CONTENT_LENGTH {
            continue;
        }
        req = req.header(name, value);
    }
    let body = axum::body::to_bytes(body, 16 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let resp = match req.body(body).send().await {
        Ok(r) => r,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("upstream error: {e}")).into_response();
        }
    };
    let status = resp.status();
    let mut builder = Response::builder().status(status);
    if let Some(ct) = resp.headers().get(header::CONTENT_TYPE) {
        builder = builder.header(header::CONTENT_TYPE, ct.clone());
    }
    match resp.bytes().await {
        Ok(bytes) => match builder.body(Body::from(bytes)) {
            Ok(resp) => resp,
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

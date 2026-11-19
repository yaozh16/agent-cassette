//! Host 头前置分发：透明 MITM 的入口层。
//!
//! 在 axum 路由前检查请求的 Host 头，命中 `[vcr.upstreams]` 注册表即短路进
//! VcrService（完全绕过 LLM 路由——外部服务的 `/v1/chat/completions` 类路径
//! 会与 LLM 路由撞车，不能靠 fallback 甄别）；未命中原样放行，LLM 流量零影响。

use std::sync::Arc;

use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::header::HOST;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::gateway::Gateway;

pub async fn host_dispatch(
    State(gateway): State<Arc<Gateway>>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .map(|host| host.split(':').next().unwrap_or("").to_ascii_lowercase());
    let Some(host) = host else {
        return next.run(request).await;
    };
    let Some(vcr) = gateway.vcr() else {
        return next.run(request).await;
    };
    if vcr.upstream_for(&host).is_none() {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let limit = vcr.config().max_body_bytes;
    let body = match to_bytes(body, limit).await {
        Ok(body) => body,
        Err(error) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                format!("vcr request body exceeds limit {limit}: {error}"),
            )
                .into_response()
        }
    };
    vcr.handle(&host, parts.method, parts.uri, parts.headers, body)
        .await
}

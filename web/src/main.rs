//! Agent Cassette 管理前端（独立二进制，可选部署）。
//!
//! 职责：托管 React 构建产物（web/dist），并把同源 /api 代理到核心控制面 API。
//! 默认前台运行；`-d` 后台启动，`stop` / `status` 管理后台实例。
//! 核心服务控制面地址通过本机服务注册自动发现。
//! 环境变量（--dist 未显式给出时回退）：
//! - AGENT_CASSETTE_WEB_DIST：静态产物目录（发布版默认使用内嵌资源，源码构建默认 web/dist）

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use agent_cassette::common::daemon;
use agent_cassette::common::helpers::error::{Error, Result};
use axum::body::Body;
use axum::extract::{OriginalUri, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::Router;
use clap::{Parser, Subcommand};
use reqwest::Client;
use tower_http::services::{ServeDir, ServeFile};

struct AppState {
    client: Client,
}

#[derive(serde::Serialize)]
struct ConnectionInfo {
    endpoint: String,
}

#[derive(Parser)]
#[command(
    name = "agent-cassette-web",
    version,
    about = "Agent Cassette management UI (static assets + /api proxy to the control plane)",
    subcommand_precedence_over_arg = true
)]
struct Cli {
    /// Listen address for the web UI
    #[arg(
        long,
        env = "AGENT_CASSETTE_WEB_ADDR",
        default_value = "127.0.0.1:8081"
    )]
    listen: String,
    /// Static asset directory (React build output)
    #[arg(long, env = "AGENT_CASSETTE_WEB_DIST")]
    #[cfg_attr(not(feature = "embedded-ui"), arg(default_value = "web/dist"))]
    dist: Option<String>,
    /// Run in background (daemon); foreground is the default
    #[arg(short, long)]
    daemon: bool,
    /// PID file for background mode (default: data/agent-cassette-web.pid)
    #[arg(long, global = true)]
    pid_file: Option<PathBuf>,
    /// Log file for background mode (default: data/agent-cassette-web.log)
    #[arg(long, global = true)]
    log_file: Option<PathBuf>,
    /// Internal entry for the background child process
    #[arg(long, hide = true)]
    daemon_child: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Stop the background (-d) instance
    Stop,
    /// Show whether the background (-d) instance is running
    Status,
}

impl Cli {
    fn pid_file(&self) -> PathBuf {
        self.pid_file
            .clone()
            .unwrap_or_else(|| PathBuf::from("data/agent-cassette-web.pid"))
    }

    fn log_file(&self) -> PathBuf {
        self.log_file
            .clone()
            .unwrap_or_else(|| PathBuf::from("data/agent-cassette-web.log"))
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Some(Command::Stop) => return daemon::stop(&cli.pid_file()),
        Some(Command::Status) => {
            daemon::status(&cli.pid_file())?;
            return Ok(());
        }
        None => {}
    }

    if cli.daemon {
        let pid_file = cli.pid_file();
        let log_file = cli.log_file();
        let mut child_args = vec![
            "--daemon-child".to_string(),
            "--pid-file".to_string(),
            pid_file.display().to_string(),
            "--log-file".to_string(),
            log_file.display().to_string(),
            "--listen".to_string(),
            cli.listen.clone(),
        ];
        if let Some(dist) = &cli.dist {
            child_args.extend(["--dist".to_string(), dist.clone()]);
        }
        return daemon::start(&child_args, &pid_file, &log_file);
    }

    let daemon_child = cli.daemon_child;
    let _instance_lock = if daemon_child {
        Some(daemon::acquire_instance_lock(&cli.pid_file())?)
    } else {
        None
    };
    let readiness_pid_file = daemon_child.then(|| cli.pid_file());
    let result = serve(&cli, readiness_pid_file.as_deref()).await;
    if daemon_child {
        let _ = std::fs::remove_file(cli.pid_file());
        let _ = daemon::clear_readiness(&cli.pid_file());
    }
    result
}

async fn serve(cli: &Cli, readiness_pid_file: Option<&std::path::Path>) -> Result<()> {
    let state = Arc::new(AppState {
        client: Client::new(),
    });

    let app = Router::new()
        .route("/api/connection", get(connection_info))
        .route("/api/{*path}", any(api_proxy))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(state);
    let app = with_ui(app, cli.dist.as_deref());

    let listener = tokio::net::TcpListener::bind(&cli.listen)
        .await
        .map_err(|e| Error::Invalid(format!("cannot bind {}: {e}", cli.listen)))?;
    let mut address = listener.local_addr()?;
    if address.ip().is_unspecified() {
        address.set_ip(if address.is_ipv6() {
            std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
        } else {
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
        });
    }
    let endpoint = format!("http://{address}");
    tracing::info!(url = %endpoint, "web ui listening");
    if let Some(pid_file) = readiness_pid_file {
        daemon::publish_readiness(pid_file, &[endpoint])?;
    }
    axum::serve(listener, app)
        .await
        .map_err(|e| Error::Internal(format!("web serve: {e}")))
}

fn with_ui(mut app: Router, dist: Option<&str>) -> Router {
    // 仅页面路由返回应用入口。帮助文档和其他资源按文件路径提供。
    let pages = [
        "/help",
        "/help/",
        "/help/{*path}",
        "/overview",
        "/groups",
        "/groups/{group}",
        "/groups/{group}/overview",
        "/groups/{group}/config",
        "/groups/{group}/scripts",
        "/groups/{group}/observe",
        "/groups/{group}/record",
        "/groups/{group}/replay",
        "/groups/{group}/scripts/{id}",
        "/observe",
        "/observe/sessions/{session}",
        "/workloads",
        "/workloads/{*path}",
        "/settings",
        "/settings/governance",
        "/settings/usage",
        "/settings/capture",
        "/settings/diagnostics",
        "/upstreams/{id}",
        "/upstreams",
        "/scripts",
        "/scripts/{id}",
        "/profile",
        "/telemetry",
        "/governance",
    ];
    #[cfg(feature = "embedded-ui")]
    if dist.is_none() {
        for route in pages {
            app = app.route(route, get(|| async { embedded_file("index.html") }));
        }
        return app.fallback(get(|OriginalUri(uri): OriginalUri| async move {
            embedded_file(uri.path().trim_start_matches('/'))
        }));
    }

    let dir = PathBuf::from(dist.unwrap_or("web/dist"));
    for route in pages {
        app = app.route_service(route, ServeFile::new(dir.join("index.html")));
    }
    app.fallback_service(ServeDir::new(dir))
}

#[cfg(feature = "embedded-ui")]
fn embedded_file(path: &str) -> Response {
    static UI: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/dist");
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(file) = UI.get_file(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    ([(header::CONTENT_TYPE, mime.as_ref())], file.contents()).into_response()
}

async fn connection_info() -> Response {
    match agent_cassette::common::service_discovery::discover_agent_endpoint() {
        Ok(endpoint) => axum::Json(ConnectionInfo { endpoint }).into_response(),
        Err(error) => (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("agent-cassette discovery failed: {error}"),
        )
            .into_response(),
    }
}

/// 同源代理：把 /api/* 转发到核心控制面，保持方法、查询串与请求体。
/// 仅代理控制面白名单（/internal/*）；数据面保持仅本机直连，
/// 避免 web 暴露为开放代理（绑定非 loopback 时尤甚）。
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
    let is_control_plane = upstream_path == "/internal" || upstream_path.starts_with("/internal/");
    if !is_control_plane {
        return (
            StatusCode::FORBIDDEN,
            "only /internal/* control-plane paths are proxied",
        )
            .into_response();
    }
    let api_base = match agent_cassette::common::service_discovery::discover_agent_endpoint() {
        Ok(endpoint) => endpoint,
        Err(error) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                format!("agent-cassette discovery failed: {error}"),
            )
                .into_response();
        }
    };
    let url = format!("{api_base}{upstream_path}");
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
    for name in [header::CONTENT_TYPE, header::ETAG] {
        if let Some(value) = resp.headers().get(&name) {
            builder = builder.header(name, value.clone());
        }
    }
    match resp.bytes().await {
        Ok(bytes) => match builder.body(Body::from(bytes)) {
            Ok(resp) => resp,
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

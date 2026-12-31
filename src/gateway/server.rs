use std::path::PathBuf;
use std::sync::Arc;

use axum::serve::ListenerExt;
use axum::Router;
use tokio::net::TcpListener;

use crate::common::helpers::error::Result;
use crate::control::group::GroupControl;
use crate::control::script::ScriptControl;
use crate::control::state::ControlStateHandle;
use crate::control::AccountControl;
use crate::proxy::Governance;
use crate::telemetry::Ingestor;

use super::auth::Auth;
use super::control::actrail::ActrailPreferenceHandle;
use super::router::GroupRouter;
use super::telemetry::EdgeTelemetry;
use super::{routes, transport, GatewayConfig};
use crate::mcp::McpService;
use crate::recorder::actrail::ActrailWebClient;

pub struct Gateway {
    pub(super) router: Arc<GroupRouter>,
    pub(super) auth: Arc<dyn Auth>,
    pub(super) telemetry: Arc<EdgeTelemetry>,
    groups: Arc<GroupControl>,
    governance: Arc<dyn Governance>,
    telemetry_reader: Arc<Ingestor>,
    script_control: Arc<ScriptControl>,
    actrail: Arc<ActrailPreferenceHandle>,
    actrail_capture: Arc<ActrailWebClient>,
    mcp: Arc<McpService>,
    state: Arc<ControlStateHandle>,
    account_control: Arc<dyn AccountControl>,
    replay_engine: Option<Arc<crate::replay::ReplayEngine>>,
    extension_routes: axum::Router,
    vcr: Option<Arc<crate::vcr::VcrService>>,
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
    pub(crate) async fn bind_routes(
        app: Router,
        listen: &str,
        cert: Option<&std::path::Path>,
        key: Option<&std::path::Path>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(listen).await?;
        let address = display_address(listener.local_addr()?);
        let tls_acceptor = match (cert, key) {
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
                axum::serve(
                    listener,
                    self.app
                        .into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                .map_err(|error| {
                    crate::common::helpers::error::Error::Internal(format!("serve: {error}"))
                })
            }
        }
    }
}

impl Gateway {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn Auth>,
        telemetry: Arc<EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
        account_control: Arc<dyn AccountControl>,
    ) -> Self {
        Self::from_parts(
            config,
            router,
            groups,
            auth,
            telemetry,
            governance,
            telemetry_reader,
            script_control,
            state,
            account_control,
            config.transport.tls_cert.clone(),
            config.transport.tls_key.clone(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_in(
        config: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn Auth>,
        telemetry: Arc<EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
        account_control: Arc<dyn AccountControl>,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Self {
        let (tls_cert, tls_key) = config.transport.resolve_tls_paths(directory);
        Self::from_parts(
            config,
            router,
            groups,
            auth,
            telemetry,
            governance,
            telemetry_reader,
            script_control,
            state,
            account_control,
            tls_cert,
            tls_key,
        )
        // AcTrail 偏好：new_in 路径从运行目录 data/ 加载（默认 disabled）；
        // 其余构造路径（测试 Gateway::new）用纯内存实例，无需改签名。
        .with_actrail(ActrailPreferenceHandle::load(
            directory.root().join("data/actrail-preference.json"),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        config: &GatewayConfig,
        router: Arc<GroupRouter>,
        groups: Arc<GroupControl>,
        auth: Arc<dyn Auth>,
        telemetry: Arc<EdgeTelemetry>,
        governance: Arc<dyn Governance>,
        telemetry_reader: Arc<Ingestor>,
        script_control: Arc<ScriptControl>,
        state: Arc<ControlStateHandle>,
        account_control: Arc<dyn AccountControl>,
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
            actrail: ActrailPreferenceHandle::in_memory(),
            actrail_capture: Arc::new(ActrailWebClient::new(
                &crate::recorder::actrail::ActrailCaptureConfig::default(),
            )),
            mcp: McpService::new(
                crate::mcp::McpStore::new(std::path::PathBuf::from(
                    crate::mcp::McpConfig::default().root,
                )),
                crate::mcp::McpConfig::default().replay_timing,
            ),
            state,
            account_control,
            replay_engine: None,
            extension_routes: axum::Router::new(),
            vcr: None,
            listen: config.transport.effective_listen_addr(),
            tls_cert,
            tls_key,
        }
    }

    pub fn router(&self) -> &Arc<GroupRouter> {
        &self.router
    }

    pub fn actrail(&self) -> &Arc<ActrailPreferenceHandle> {
        &self.actrail
    }

    /// bootstrap 装配配置驱动的行为捕获客户端（actrailweb API 地址来源
    /// `[recorder.actrail.capture]`）。
    pub fn with_actrail_capture(mut self, client: Arc<ActrailWebClient>) -> Self {
        self.actrail_capture = client;
        self
    }

    pub fn actrail_capture(&self) -> &Arc<ActrailWebClient> {
        &self.actrail_capture
    }

    /// bootstrap 装配 default 组的回放引擎句柄（锁带会话释放用）。
    /// None = 未装配（测试 Gateway 等），释放端点返回不可用。
    pub fn with_replay_engine(mut self, engine: Arc<crate::replay::ReplayEngine>) -> Self {
        self.replay_engine = Some(engine);
        self
    }

    pub fn replay_engine(&self) -> Option<&Arc<crate::replay::ReplayEngine>> {
        self.replay_engine.as_ref()
    }

    /// bootstrap 装配配置驱动的 MCP 网关服务（root 按运行目录解析）。
    pub fn with_mcp(mut self, service: Arc<McpService>) -> Self {
        self.mcp = service;
        self
    }

    pub fn mcp(&self) -> &Arc<McpService> {
        &self.mcp
    }

    /// bootstrap 装配 VCR 劫持服务（Host 白名单录制/回放外部 HTTP）。
    pub(crate) fn with_extension_routes(mut self, routes: axum::Router) -> Self {
        self.extension_routes = routes;
        self
    }

    pub fn with_vcr(mut self, service: Arc<crate::vcr::VcrService>) -> Self {
        self.vcr = Some(service);
        self
    }

    pub fn vcr(&self) -> Option<&Arc<crate::vcr::VcrService>> {
        self.vcr.as_ref()
    }

    pub fn with_actrail(mut self, handle: Arc<ActrailPreferenceHandle>) -> Self {
        self.actrail = handle;
        self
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

    pub fn account_control(&self) -> &Arc<dyn AccountControl> {
        &self.account_control
    }

    pub async fn bind(self: Arc<Self>) -> Result<GatewayServer> {
        let app = routes::build(self.clone()).merge(self.extension_routes.clone());
        GatewayServer::bind_routes(
            app,
            &self.listen,
            self.tls_cert.as_deref(),
            self.tls_key.as_deref(),
        )
        .await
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

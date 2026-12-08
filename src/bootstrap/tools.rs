//! 纯工具进程只装配沙箱、遥测和网关传输。
use crate::{
    common::{
        config::Config,
        helpers::error::Result,
        operation_directory::{create_operation_directory, OperationDirectoryConfig},
    },
    gateway::{
        auth::{create_auth, AuthConfig},
        transport::TransportConfig,
        GatewayServer,
    },
    telemetry::{start_telemetry_in, TelemetryConfig},
    tool::ToolConfig,
};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Gateway {
    transport: TransportConfig,
    auth: AuthConfig,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Settings {
    operation_directory: OperationDirectoryConfig,
    gateway: Gateway,
    tool: ToolConfig,
    telemetry: TelemetryConfig,
}

pub async fn serve_tools(raw: &str) -> Result<()> {
    let config: Settings = toml::from_str(raw)?;
    config.gateway.transport.validate()?;
    config.telemetry.validate()?;
    config.operation_directory.validate()?;
    let directory = create_operation_directory(&config.operation_directory)?;
    let telemetry = start_telemetry_in(&config.telemetry, &directory)?;
    let routes = crate::tool::routes(
        &config.tool,
        &directory,
        create_auth(&config.gateway.auth),
        telemetry.sink(),
    )?;
    let transport = config.gateway.transport;
    let (cert, key) = transport.resolve_tls_paths(&directory);
    GatewayServer::bind_routes(
        routes,
        &transport.effective_listen_addr(),
        cert.as_deref(),
        key.as_deref(),
    )
    .await?
    .serve()
    .await
}

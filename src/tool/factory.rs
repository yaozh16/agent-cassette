//! 通过工厂将工具能力与网关组合。
use super::ToolConfig;
use super::{protocol, service, trace::file_store};
use crate::{
    common::{helpers::error::Result, operation_directory::OperationDirectory},
    gateway::auth::Auth,
};
use std::sync::Arc;
pub(crate) fn routes(
    cfg: &ToolConfig,
    dir: &OperationDirectory,
    auth: Arc<dyn Auth>,
    telemetry: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
) -> Result<axum::Router> {
    Ok(service::router(
        file_store(dir.resolve(&cfg.trace.root)),
        protocol::connect(&cfg.protocol)?,
        auth,
        telemetry,
    ))
}

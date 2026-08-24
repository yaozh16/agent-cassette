use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::{Exporter, FileExporter, Ingestor, TelemetryConfig};

pub fn start_telemetry(cfg: &TelemetryConfig) -> Result<Arc<Ingestor>> {
    let exporter: Arc<dyn Exporter> = Arc::new(FileExporter::new(cfg.export_path.clone()));
    Ingestor::start(cfg, exporter)
}

pub fn start_telemetry_in(
    cfg: &TelemetryConfig,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Result<Arc<Ingestor>> {
    start_telemetry(&cfg.resolve_paths(directory))
}

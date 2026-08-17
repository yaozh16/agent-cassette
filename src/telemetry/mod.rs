//! 全量打点导出器。

use std::sync::Arc;

use crate::common::contracts::telemetry::event::TelemetryEvent;
use crate::common::helpers::error::Result;

pub mod buffer;
pub mod clock;
pub mod config;
pub mod correlate;
pub mod export;
pub mod ingest;

pub use buffer::*;
pub use clock::*;
pub use config::*;
pub use correlate::*;
pub use export::*;
pub use ingest::*;

/// 启动打点导出器，返回可注入各容器的 Ingestor。
pub fn start_telemetry(cfg: &TelemetryConfig) -> Result<Arc<Ingestor>> {
    let exporter: Arc<dyn Exporter> = Arc::new(FileExporter::new(cfg.export_path.clone()));
    Ingestor::start(cfg, exporter)
}

pub type TelemetryEventBatch = Vec<TelemetryEvent>;

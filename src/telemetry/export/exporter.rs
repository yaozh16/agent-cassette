use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use crate::common::contracts::telemetry::event::TelemetryEvent;
use crate::common::helpers::error::Result;

pub trait Exporter: Send + Sync {
    fn export(&self, events: &[TelemetryEvent]) -> Result<()>;
}

/// NDJSON 追加写导出。
pub struct FileExporter {
    path: PathBuf,
}

impl FileExporter {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Exporter for FileExporter {
    fn export(&self, events: &[TelemetryEvent]) -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        for ev in events {
            let line = serde_json::to_string(ev)?;
            writeln!(file, "{line}")?;
        }
        Ok(())
    }
}

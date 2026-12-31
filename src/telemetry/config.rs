//! Configuration fields and generated documentation for telemetry.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TelemetryConfig {
    /// Telemetry NDJSON output file, relative to operation_directory.root.
    #[serde(default = "default_export")]
    pub export_path: PathBuf,
    /// Maximum number of queued telemetry events. Must be greater than zero.
    #[serde(default = "default_capacity")]
    pub buffer_capacity: usize,
    /// Interval between telemetry flushes in milliseconds. Use a positive value.
    #[serde(default = "default_flush_ms")]
    pub flush_interval_ms: u64,
}

fn default_export() -> PathBuf {
    PathBuf::from("data/telemetry.ndjson")
}

fn default_capacity() -> usize {
    1024
}

fn default_flush_ms() -> u64 {
    50
}

impl crate::common::config::Config for TelemetryConfig {
    fn summary() -> &'static str {
        "telemetry export: ingest, correlation, buffering, export"
    }

    fn validate(&self) -> Result<()> {
        if self.export_path.as_os_str().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "telemetry.export_path must not be empty".into(),
            ));
        }
        if self.buffer_capacity == 0 {
            return Err(crate::common::helpers::error::Error::Invalid(
                "telemetry.buffer_capacity must be > 0".into(),
            ));
        }
        Ok(())
    }
}

impl TelemetryConfig {
    pub fn resolve_paths(
        &self,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> Self {
        let mut resolved = self.clone();
        resolved.export_path = directory.resolve(&self.export_path);
        resolved
    }
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            export_path: default_export(),
            buffer_capacity: default_capacity(),
            flush_interval_ms: default_flush_ms(),
        }
    }
}

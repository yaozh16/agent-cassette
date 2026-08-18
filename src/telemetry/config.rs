use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TelemetryConfig {
    pub export_path: PathBuf,
    #[serde(default = "default_capacity")]
    pub buffer_capacity: usize,
    #[serde(default = "default_flush_ms")]
    pub flush_interval_ms: u64,
}

fn default_capacity() -> usize {
    1024
}

fn default_flush_ms() -> u64 {
    50
}

impl crate::common::config::Config for TelemetryConfig {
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

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            export_path: std::path::PathBuf::new(),
            buffer_capacity: default_capacity(),
            flush_interval_ms: default_flush_ms(),
        }
    }
}

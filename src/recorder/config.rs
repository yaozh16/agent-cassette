use serde::{Deserialize, Serialize};

use super::builder::config::BuilderConfig;
use super::format::config::FormatterConfig;
use super::session::config::SessionConfig;
use super::telemetry::config::RecorderTelemetryConfig;
use super::trim::config::TrimConfig;
use super::version::config::VersionConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecorderConfig {
    pub session: SessionConfig,
    pub builder: BuilderConfig,
    pub trim: TrimConfig,
    pub format: FormatterConfig,
    pub version: VersionConfig,
    pub telemetry: RecorderTelemetryConfig,
}

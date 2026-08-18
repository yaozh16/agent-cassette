use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::builder::config::BuilderConfig;
use super::format::config::FormatterConfig;
use super::session::config::SessionConfig;
use super::telemetry::config::RecorderTelemetryConfig;
use super::trim::config::TrimConfig;
use super::version::config::VersionConfig;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecorderConfig {
    pub session: SessionConfig,
    pub builder: BuilderConfig,
    pub trim: TrimConfig,
    pub format: FormatterConfig,
    pub version: VersionConfig,
    pub telemetry: RecorderTelemetryConfig,
}

impl crate::common::config::Config for RecorderConfig {}

impl Default for RecorderConfig {
    fn default() -> Self {
        Self {
            session: Default::default(),
            builder: Default::default(),
            trim: Default::default(),
            format: Default::default(),
            version: Default::default(),
            telemetry: Default::default(),
        }
    }
}

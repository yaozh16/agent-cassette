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
    #[serde(default)]
    pub session: SessionConfig,
    #[serde(default)]
    pub builder: BuilderConfig,
    pub trim: TrimConfig,
    pub format: FormatterConfig,
    #[serde(default)]
    pub version: VersionConfig,
    #[serde(default)]
    pub telemetry: RecorderTelemetryConfig,
}

impl crate::common::config::Config for RecorderConfig {
    fn summary() -> &'static str {
        "recording and script production: session capture, script build, tool trim, format, versioning"
    }

    fn example() -> &'static str {
        "[recorder.format]\nprovider = \"openai\""
    }
}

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

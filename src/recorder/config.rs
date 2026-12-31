//! Configuration fields and generated documentation for recorder.

use schemars::JsonSchema;
use serde::Serialize;

use super::actrail::config::ActrailConfig;
use super::builder::config::BuilderConfig;
use super::format::config::FormatterConfig;
use super::hook::RecorderHookConfig;
use super::session::config::SessionConfig;
use super::telemetry::config::RecorderTelemetryConfig;
use super::trim::config::TrimConfig;
use super::version::config::VersionConfig;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecorderConfig {
    /// Recording session metadata settings.
    #[serde(default)]
    pub session: SessionConfig,
    /// Script construction settings. Reserved for future configuration.
    #[serde(default)]
    pub builder: BuilderConfig,
    /// Recorded tool call filtering.
    pub trim: TrimConfig,
    /// Script output format settings.
    pub format: FormatterConfig,
    /// Recording hook execution and storage settings.
    #[serde(default)]
    pub hook: RecorderHookConfig,
    /// Actrail export and behavior capture settings.
    #[serde(default)]
    pub actrail: ActrailConfig,
    /// Script version settings. Reserved for future configuration.
    #[serde(default)]
    pub version: VersionConfig,
    /// Recording telemetry settings. Reserved for future configuration.
    #[serde(default)]
    pub telemetry: RecorderTelemetryConfig,
}

impl crate::common::config::Config for RecorderConfig {
    fn summary() -> &'static str {
        "recording and script production: session capture, script build, tool trim, format, versioning"
    }

    fn validate(&self) -> crate::common::helpers::error::Result<()> {
        self.hook.validate()?;
        self.actrail.validate()
    }
}

impl Default for RecorderConfig {
    fn default() -> Self {
        Self {
            session: Default::default(),
            builder: Default::default(),
            trim: Default::default(),
            format: Default::default(),
            hook: Default::default(),
            actrail: Default::default(),
            version: Default::default(),
            telemetry: Default::default(),
        }
    }
}

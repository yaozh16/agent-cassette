//! Configuration fields and generated documentation for replay.

use schemars::JsonSchema;
use serde::Serialize;

use super::fallback::config::FallbackConfig;
use super::fault::config::FaultConfig;
use super::hook::ReplayHookConfig;
use super::matcher::config::MatcherConfig;
use super::probe::config::ProbeConfig;
use super::shaping::config::ShapingConfig;
use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayConfig {
    /// Selection among scripts matching the same request.
    #[serde(default)]
    pub matcher: MatcherConfig,
    /// Response chunk timing settings.
    pub shaping: ShapingConfig,
    /// Response delay and failure injection settings.
    pub fault: FaultConfig,
    /// Replay hook execution settings.
    #[serde(default)]
    pub hook: ReplayHookConfig,
    /// Seed for reproducible candidate selection and fault timing.
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Real upstream probe settings, independent of shaping mode.
    #[serde(default)]
    pub probe: ProbeConfig,
    /// Behavior when a matching script is unavailable.
    #[serde(default)]
    pub fallback: FallbackConfig,
}

fn default_seed() -> u64 {
    42
}

impl crate::common::config::Config for ReplayConfig {
    fn summary() -> &'static str {
        "replay engine: request matching, latency shaping, fault injection, probe-synced replay"
    }

    fn validate(&self) -> Result<()> {
        self.hook.validate()?;
        self.probe.validate()?;
        Ok(())
    }
}

impl Default for ReplayConfig {
    fn default() -> Self {
        Self {
            matcher: Default::default(),
            shaping: Default::default(),
            fault: Default::default(),
            hook: Default::default(),
            seed: default_seed(),
            probe: Default::default(),
            fallback: Default::default(),
        }
    }
}

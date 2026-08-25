use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::fallback::config::FallbackConfig;
use super::fault::config::FaultConfig;
use super::hook::ReplayHookConfig;
use super::matcher::config::MatcherConfig;
use super::probe::config::ProbeConfig;
use super::shaping::config::ShapingConfig;
use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplayConfig {
    #[serde(default)]
    pub matcher: MatcherConfig,
    pub shaping: ShapingConfig,
    pub fault: FaultConfig,
    #[serde(default)]
    pub hook: ReplayHookConfig,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub probe: ProbeConfig,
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

    fn example() -> &'static str {
        "[replay.shaping]\nmode = \"recorded\"\n[replay.probe]\nmode = \"sync\""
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

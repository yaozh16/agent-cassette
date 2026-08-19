use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatcherStrategy {
    Exact,
    Prefix,
    MaxMatch,
    Structured,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatcherConfig {
    #[serde(default = "default_strategy")]
    pub strategy: MatcherStrategy,
}

fn default_strategy() -> MatcherStrategy {
    MatcherStrategy::Prefix
}

impl crate::common::config::Config for MatcherConfig {}

impl Default for MatcherStrategy {
    fn default() -> Self {
        Self::Prefix
    }
}

impl Default for MatcherConfig {
    fn default() -> Self {
        Self {
            strategy: MatcherStrategy::default(),
        }
    }
}

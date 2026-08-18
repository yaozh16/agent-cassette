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
    pub strategy: MatcherStrategy,
}

impl crate::common::config::Config for MatcherConfig {}

impl Default for MatcherStrategy {
    fn default() -> Self {
        Self::Exact
    }
}

impl Default for MatcherConfig {
    fn default() -> Self {
        Self {
            strategy: MatcherStrategy::default(),
        }
    }
}

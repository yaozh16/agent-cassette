use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrajectoryConfig {}

impl crate::common::config::Config for TrajectoryConfig {}

impl Default for TrajectoryConfig {
    fn default() -> Self {
        Self {}
    }
}

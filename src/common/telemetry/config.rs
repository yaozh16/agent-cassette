use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SinkConfig {
    #[serde(default = "default_buffer")]
    pub buffer: usize,
}

fn default_buffer() -> usize {
    1024
}

impl crate::common::config::Config for SinkConfig {}

impl Default for SinkConfig {
    fn default() -> Self {
        Self {
            buffer: default_buffer(),
        }
    }
}

//! Configuration fields and generated documentation for common::telemetry.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SinkConfig {
    /// Maximum number of telemetry events buffered by the sink.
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

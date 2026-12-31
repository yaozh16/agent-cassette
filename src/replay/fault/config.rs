//! Configuration fields and generated documentation for replay::fault.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FaultConfig {
    /// Enable heavy-tail delays, mid-stream pauses, and stream resets. The error_code override is independent of this switch.
    #[serde(default)]
    pub enabled: bool,
    /// Extra delay in milliseconds for each selected chunk after the first chunk.
    #[serde(default)]
    pub heavy_tail_ms: u32,
    /// Probability from 0.0 to 1.0 of adding heavy_tail_ms to each chunk after the first.
    #[serde(default)]
    pub heavy_tail_prob: f64,
    /// Optional zero-based chunk index at which to add a 1000 ms pause. Omit to disable the pause.
    #[serde(default)]
    pub mid_stream_after: Option<usize>,
    /// Optional zero-based chunk index at which to terminate the stream before emitting that chunk. Omit to disable early termination.
    #[serde(default)]
    pub reset_after: Option<usize>,
    /// Optional error type string returned in an injected SSE error response instead of script content, even when enabled is false. Omit for normal replay.
    #[serde(default)]
    pub error_code: Option<String>,
}

impl crate::common::config::Config for FaultConfig {}

impl Default for FaultConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            heavy_tail_ms: 0,
            heavy_tail_prob: 0.0,
            mid_stream_after: None,
            reset_after: None,
            error_code: None,
        }
    }
}

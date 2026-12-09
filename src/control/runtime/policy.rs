//! Configuration fields and generated documentation for control::runtime.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;
use crate::replay::fallback::config::FallbackConfig;
use crate::replay::matcher::config::SelectPolicy;
use crate::replay::probe::config::ProbeConfig;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Forward,
    Replay,
    Mixed,
    #[serde(rename = "replay-proxy")]
    ReplayProxy,
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Forward => "forward",
            Mode::Replay => "replay",
            Mode::Mixed => "mixed",
            Mode::ReplayProxy => "replay-proxy",
        }
    }
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Replay
    }
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct DirectShapePolicy {
    /// Delay before the first response chunk in milliseconds (time to first token).
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    /// Delay between subsequent response chunks in milliseconds (time per output token setting).
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
}

fn default_ttft() -> u32 {
    50
}

fn default_tpot() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct ShapingPolicy {
    /// Timing mode: direct = fixed delays, model = delays estimated from load and prefix length, recorded = original script timestamps. Probe behavior is configured separately under replay.probe.
    #[serde(default = "default_shaping_mode")]
    pub mode: String,
    /// Runtime overrides for fixed first-chunk and inter-chunk delays.
    pub direct: DirectShapePolicy,
}

fn default_shaping_mode() -> String {
    "direct".to_string()
}

/// model 档整形参数（运行期可调；缺省使用启动配置）。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct ModelShapePolicy {
    /// Delay before the first response chunk in milliseconds (time to first token).
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    /// Delay between subsequent response chunks in milliseconds (time per output token setting).
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
    /// Concurrency threshold above which the model increases first-chunk latency. This models delay and does not reject requests.
    #[serde(default = "default_queue_limit")]
    pub queue_limit: usize,
    /// Simulated KV cache hit fraction from 0.0 to 1.0. Higher values reduce first-chunk latency. Values are clamped to this range.
    #[serde(default)]
    pub cache_hit_rate: f64,
    /// Prefix processing rate in tokens per millisecond. Prefix length divided by this rate adds to first-chunk latency. The effective minimum is 0.001.
    #[serde(default = "default_tokens_per_ms")]
    pub tokens_per_ms: f64,
    /// Simulate separate prefill and decode stages. When enabled, base first-chunk latency increases by 50% and the inter-chunk delay is halved.
    #[serde(default)]
    pub pd_separated: bool,
}

fn default_queue_limit() -> usize {
    100
}

fn default_tokens_per_ms() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct FaultPolicy {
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

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct ProxyPolicy {
    /// Record forwarded requests and responses into scripts when enabled.
    #[serde(default)]
    pub recording: bool,
}

/// 运行策略：由控制面维护、数据面（gateway/replay）读取。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
pub struct RuntimePolicy {
    /// Request mode: forward = upstream response, replay = script response, mixed = shaped upstream response, replay-proxy = probe-synchronized script response.
    #[serde(default = "default_mode")]
    pub mode: Mode,
    /// Seed for reproducible candidate selection and fault timing.
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Runtime response timing settings.
    pub shaping: ShapingPolicy,
    /// Runtime fault injection settings.
    pub fault: FaultPolicy,
    /// Runtime upstream forwarding settings.
    #[serde(default)]
    pub proxy: ProxyPolicy,
    /// Runtime probe settings.
    #[serde(default)]
    pub probe: ProbeConfig,
    /// Behavior when no script matches or a selected script cannot be reloaded.
    #[serde(default)]
    pub fallback: FallbackConfig,
    /// Candidate selection: latest = newest recording (default), first = oldest recording, weighted = random selection by node weight, seed = uniform random selection. Random choices use the replay seed and request signature. Candidates are ordered by recording time, then script ID. Omit to use the startup matcher policy.
    #[serde(default)]
    pub matcher_select: Option<SelectPolicy>,
    /// Optional latency model overrides. Omit to use startup model parameters.
    #[serde(default)]
    pub model: Option<ModelShapePolicy>,
}

fn default_mode() -> Mode {
    Mode::Replay
}

fn default_seed() -> u64 {
    42
}

impl Default for RuntimePolicy {
    fn default() -> Self {
        Self {
            mode: Mode::Replay,
            seed: 42,
            shaping: ShapingPolicy {
                mode: "direct".to_string(),
                direct: DirectShapePolicy {
                    ttft_ms: 50,
                    tpot_ms: 20,
                },
            },
            fault: FaultPolicy {
                enabled: false,
                heavy_tail_ms: 0,
                heavy_tail_prob: 0.0,
                mid_stream_after: None,
                reset_after: None,
                error_code: None,
            },
            proxy: ProxyPolicy { recording: false },
            probe: ProbeConfig::default(),
            fallback: FallbackConfig::default(),
            matcher_select: None,
            model: None,
        }
    }
}

impl crate::common::config::Config for DirectShapePolicy {}
impl crate::common::config::Config for ShapingPolicy {}
impl crate::common::config::Config for ModelShapePolicy {}
impl crate::common::config::Config for FaultPolicy {}
impl crate::common::config::Config for ProxyPolicy {}
impl crate::common::config::Config for RuntimePolicy {
    fn validate(&self) -> Result<()> {
        if !matches!(self.shaping.mode.as_str(), "direct" | "model" | "recorded") {
            return Err(crate::common::helpers::error::Error::Invalid(format!(
                "policy.shaping.mode '{}' must be direct/model/recorded",
                self.shaping.mode
            )));
        }
        self.probe.validate()?;
        self.fallback.validate()?;
        Ok(())
    }
}

impl Default for DirectShapePolicy {
    fn default() -> Self {
        Self {
            ttft_ms: default_ttft(),
            tpot_ms: default_tpot(),
        }
    }
}

impl Default for ShapingPolicy {
    fn default() -> Self {
        Self {
            mode: default_shaping_mode(),
            direct: Default::default(),
        }
    }
}

impl Default for ModelShapePolicy {
    fn default() -> Self {
        Self {
            ttft_ms: default_ttft(),
            tpot_ms: default_tpot(),
            queue_limit: default_queue_limit(),
            cache_hit_rate: 0.0,
            tokens_per_ms: default_tokens_per_ms(),
            pd_separated: false,
        }
    }
}

impl Default for FaultPolicy {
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

impl Default for ProxyPolicy {
    fn default() -> Self {
        Self { recording: false }
    }
}

impl toml_config_fill::ConfigField for Mode {
    type Overrides = Self;
}

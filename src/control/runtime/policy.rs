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

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DirectShapePolicy {
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
}

fn default_ttft() -> u32 {
    50
}

fn default_tpot() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ShapingPolicy {
    #[serde(default = "default_shaping_mode")]
    pub mode: String,
    pub direct: DirectShapePolicy,
}

fn default_shaping_mode() -> String {
    "direct".to_string()
}

/// model 档整形参数（运行期可调；缺省使用启动配置）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ModelShapePolicy {
    #[serde(default = "default_ttft")]
    pub ttft_ms: u32,
    #[serde(default = "default_tpot")]
    pub tpot_ms: u32,
    #[serde(default = "default_queue_limit")]
    pub queue_limit: usize,
    #[serde(default)]
    pub cache_hit_rate: f64,
    #[serde(default = "default_tokens_per_ms")]
    pub tokens_per_ms: f64,
    #[serde(default)]
    pub pd_separated: bool,
}

fn default_queue_limit() -> usize {
    100
}

fn default_tokens_per_ms() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FaultPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub heavy_tail_ms: u32,
    #[serde(default)]
    pub heavy_tail_prob: f64,
    #[serde(default)]
    pub mid_stream_after: Option<usize>,
    #[serde(default)]
    pub reset_after: Option<usize>,
    #[serde(default)]
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProxyPolicy {
    #[serde(default)]
    pub recording: bool,
}

/// 运行策略：由控制面维护、数据面（gateway/replay）读取。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RuntimePolicy {
    #[serde(default = "default_mode")]
    pub mode: Mode,
    #[serde(default = "default_seed")]
    pub seed: u64,
    pub shaping: ShapingPolicy,
    pub fault: FaultPolicy,
    #[serde(default)]
    pub proxy: ProxyPolicy,
    #[serde(default)]
    pub probe: ProbeConfig,
    /// 无匹配，或选中候选后二次加载失败时的回退策略（仓库/索引错误不回退）。
    #[serde(default)]
    pub fallback: FallbackConfig,
    /// 同 key 多候选选择策略覆盖（latest/first/weighted/seed），缺省用启动配置。
    #[serde(default)]
    pub matcher_select: Option<SelectPolicy>,
    /// model 档整形参数覆盖，缺省用启动配置。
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

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Forward,
    Replay,
    Mixed,
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Replay
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapingPolicy {
    #[serde(default = "default_shaping_mode")]
    pub mode: String,
    pub direct: DirectShapePolicy,
}

fn default_shaping_mode() -> String {
    "direct".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyPolicy {
    #[serde(default)]
    pub recording: bool,
}

/// 运行策略：由控制面维护、数据面（gateway/replay）读取。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePolicy {
    #[serde(default = "default_mode")]
    pub mode: Mode,
    #[serde(default = "default_seed")]
    pub seed: u64,
    pub shaping: ShapingPolicy,
    pub fault: FaultPolicy,
    #[serde(default)]
    pub proxy: ProxyPolicy,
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
        }
    }
}

//! Configuration fields and generated documentation for replay::probe.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;
use crate::replay::shaping::ChunkTiming;

/// 探针模式：async 仅测量；sync 门控首包/流尾。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProbeMode {
    #[default]
    Sync,
    Async,
}

impl ProbeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProbeMode::Sync => "sync",
            ProbeMode::Async => "async",
        }
    }
}

/// sync 模式下真实流尾之后的尾段节奏。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SyncTailMode {
    /// 一次性发完剩余剧本 chunk（初版默认）。
    #[default]
    Burst,
    /// 按相对整形节奏（direct / model / recorded）继续发。
    Paced,
    /// 按剧本录制时间戳发。
    Recorded,
}

impl SyncTailMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SyncTailMode::Burst => "burst",
            SyncTailMode::Paced => "paced",
            SyncTailMode::Recorded => "recorded",
        }
    }
}

/// 探针失败/超时时的回退策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProbeOnError {
    /// 回退为普通回放（按 tail 节奏），打点标记 fallback。
    #[default]
    #[serde(rename = "fallback_direct")]
    FallbackDirect,
    /// 请求直接失败。
    Fail,
}

/// 探针配置：与 shaping.mode 正交，只控制“是否探针、如何门控”。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeConfig {
    /// Enable real upstream probes during replay. The replay-proxy endpoint also enables probing.
    #[serde(default)]
    pub enabled: bool,
    /// Probe mode: sync = gate script output on upstream first response and stream completion, async = measure upstream timing without delaying script output.
    #[serde(default)]
    pub mode: ProbeMode,
    /// Tail timing after a synchronous probe completes: burst = emit remaining chunks immediately, paced = follow shaping delays, recorded = follow recorded script timestamps.
    #[serde(default)]
    pub sync_tail: SyncTailMode,
    /// Maximum output tokens requested from the probe upstream. Must be greater than zero.
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// Remove tool definitions and tool choice from probe requests when enabled.
    #[serde(default = "default_strip_tools")]
    pub strip_tools: bool,
    /// Probe timeout in milliseconds. Must be greater than zero.
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Probe failure behavior: fallback_direct = continue ordinary replay using the prepared tail timing, fail = fail the request.
    #[serde(default)]
    pub on_error: ProbeOnError,
    /// Maximum concurrent probes. Must be greater than zero. Applied at startup and not changed by runtime policy updates.
    #[serde(default = "default_max_concurrency")]
    pub max_concurrency: usize,
}

fn default_max_tokens() -> u32 {
    1
}

fn default_strip_tools() -> bool {
    true
}

fn default_timeout_ms() -> u64 {
    30_000
}

fn default_max_concurrency() -> usize {
    64
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: ProbeMode::Sync,
            sync_tail: SyncTailMode::Burst,
            max_tokens: default_max_tokens(),
            strip_tools: default_strip_tools(),
            timeout_ms: default_timeout_ms(),
            on_error: ProbeOnError::FallbackDirect,
            max_concurrency: default_max_concurrency(),
        }
    }
}

/// 探针响应计划：时序未定，执行期经 ProbeClient 发现（plan 阶段不知道 TTFT）。
#[derive(Debug, Clone)]
pub struct ProbePlan {
    pub spec: ProbeConfig,
    /// 尾段相对节奏（async 必用；sync 下仅 Paced/Recorded 使用）。
    pub tail: Vec<ChunkTiming>,
}

impl crate::common::config::Config for ProbeConfig {
    fn validate(&self) -> Result<()> {
        if self.max_tokens == 0 {
            return Err(crate::common::helpers::error::Error::Invalid(
                "replay.probe.max_tokens must be > 0".into(),
            ));
        }
        if self.timeout_ms == 0 {
            return Err(crate::common::helpers::error::Error::Invalid(
                "replay.probe.timeout_ms must be > 0".into(),
            ));
        }
        if self.max_concurrency == 0 {
            return Err(crate::common::helpers::error::Error::Invalid(
                "replay.probe.max_concurrency must be > 0".into(),
            ));
        }
        Ok(())
    }
}

impl toml_config_fill::ConfigField for ProbeMode {
    type Overrides = Self;
}

impl toml_config_fill::ConfigField for SyncTailMode {
    type Overrides = Self;
}

impl toml_config_fill::ConfigField for ProbeOnError {
    type Overrides = Self;
}

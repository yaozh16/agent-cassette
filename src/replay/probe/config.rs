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
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mode: ProbeMode,
    #[serde(default)]
    pub sync_tail: SyncTailMode,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default = "default_strip_tools")]
    pub strip_tools: bool,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub on_error: ProbeOnError,
    /// 探针并发上限（启动期资源限制，不做热调）。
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

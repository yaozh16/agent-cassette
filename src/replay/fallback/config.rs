//! Configuration fields and generated documentation for replay::fallback.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 无匹配，或选中候选后二次加载失败时的处理策略（仓库/索引错误不回退）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FallbackOnMiss {
    /// 保持现状：请求失败（502）。
    #[default]
    Error,
    /// 回退到真实转发服务。
    Forward,
}

/// 剧本缺失回退配置：与 shaping/probe 正交，只控制 miss 时是否转发。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FallbackConfig {
    /// Missing script behavior: error = fail with HTTP 502 (default), forward = forward the original request to the real upstream. Applies to no match or failure to reload a selected script. Repository and index errors do not trigger fallback.
    #[serde(default)]
    pub on_miss: FallbackOnMiss,
}

impl Default for FallbackConfig {
    fn default() -> Self {
        Self {
            on_miss: FallbackOnMiss::Error,
        }
    }
}

impl crate::common::config::Config for FallbackConfig {}

impl toml_config_fill::ConfigField for FallbackOnMiss {
    type Overrides = Self;
}

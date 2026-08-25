use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 同 key 多候选时的选择策略（候选已按录制时间稳定排序，选择可复现）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SelectPolicy {
    /// 取录制时间最新（created_at_us 最大；相同时按 id 字典序）。
    #[default]
    Latest,
    /// 取录制时间最早。
    First,
    /// 按节点 weight 随机加权（种子可复现）。
    Weighted,
    /// 确定性随机（replay.seed + 请求内容签名，均匀）。
    #[serde(rename = "seed", alias = "seeded")]
    Seed,
}

impl SelectPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            SelectPolicy::Latest => "latest",
            SelectPolicy::First => "first",
            SelectPolicy::Weighted => "weighted",
            SelectPolicy::Seed => "seed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatcherConfig {
    /// 同 key 多候选选择策略。
    #[serde(default)]
    pub select: SelectPolicy,
}

impl crate::common::config::Config for MatcherConfig {}

impl Default for MatcherConfig {
    fn default() -> Self {
        Self {
            select: SelectPolicy::default(),
        }
    }
}

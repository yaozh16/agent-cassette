use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// 会话录制参数。
pub struct SessionConfig {
    /// 是否在剧本 meta 中保留原始 LLM 请求；默认关闭，与新版行为一致。
    #[serde(default)]
    pub retain_request_raw: bool,
}

impl crate::common::config::Config for SessionConfig {}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            retain_request_raw: false,
        }
    }
}

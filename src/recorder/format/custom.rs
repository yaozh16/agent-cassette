use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

use super::ProviderFormatter;

/// 自建集群剧本格式：同 OpenAI 兼容协议，恒等转换。
pub struct CustomFormatter;

impl ProviderFormatter for CustomFormatter {
    fn format(&self, script: Script) -> Result<Script> {
        Ok(script)
    }
}

pub fn to_json(script: &Script) -> Result<serde_json::Value> {
    super::openai::to_json(script)
}

pub fn from_json(value: &serde_json::Value) -> Result<Script> {
    super::openai::from_json(value)
}

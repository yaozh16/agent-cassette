use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

use super::ProviderFormatter;

/// Anthropic 剧本格式：协议差异在 provider 适配层处理，剧本层保持自描述格式。
pub struct AnthropicFormatter;

impl ProviderFormatter for AnthropicFormatter {
    fn format(&self, script: Script) -> Result<Script> {
        Ok(script)
    }
}

pub fn to_json(script: &Script) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "provider": "anthropic",
        "format_version": 2,
        "model": script.meta.model,
        "script": script,
    }))
}

pub fn from_json(value: &serde_json::Value) -> Result<Script> {
    Ok(serde_json::from_value(value["script"].clone())?)
}

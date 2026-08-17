use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

use super::ProviderFormatter;

/// OpenAI 兼容格式：剧本本身即 OpenAI 兼容，恒等转换。
pub struct OpenAiFormatter;

impl ProviderFormatter for OpenAiFormatter {
    fn format(&self, script: Script) -> Result<Script> {
        Ok(script)
    }
}

pub fn to_json(script: &Script) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "provider": "openai",
        "format_version": 1,
        "model": script.meta.model,
        "request": script.request_raw,
        "script": script,
    }))
}

pub fn from_json(value: &serde_json::Value) -> Result<Script> {
    Ok(serde_json::from_value(value["script"].clone())?)
}

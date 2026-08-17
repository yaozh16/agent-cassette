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
    let (system, messages) = project_anthropic(script);
    Ok(serde_json::json!({
        "provider": "anthropic",
        "format_version": 1,
        "model": script.meta.model,
        "system": system,
        "messages": messages,
        "script": script,
    }))
}

pub fn from_json(value: &serde_json::Value) -> Result<Script> {
    Ok(serde_json::from_value(value["script"].clone())?)
}

fn project_anthropic(script: &Script) -> (Option<String>, Vec<serde_json::Value>) {
    let mut system = String::new();
    let mut messages = Vec::new();
    if let Some(req) = &script.request_raw {
        for m in &req.messages {
            if m.role == "system" {
                if let Some(c) = &m.content {
                    system.push_str(c);
                }
            } else {
                messages.push(serde_json::json!({
                    "role": m.role,
                    "content": m.content.clone().unwrap_or_default(),
                }));
            }
        }
    }
    (
        if system.is_empty() {
            None
        } else {
            Some(system)
        },
        messages,
    )
}

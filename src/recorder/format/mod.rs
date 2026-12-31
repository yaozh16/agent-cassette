//! 跨 Provider 剧本格式适配。

pub mod anthropic;
pub mod config;
pub mod custom;
pub mod openai;

use std::sync::Arc;

use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

pub use config::*;

pub trait ProviderFormatter: Send + Sync {
    fn format(&self, script: Script) -> Result<Script>;
}

pub fn create_formatter(cfg: &FormatterConfig) -> Arc<dyn ProviderFormatter> {
    match cfg.provider.as_str() {
        "anthropic" => Arc::new(anthropic::AnthropicFormatter),
        "custom" => Arc::new(custom::CustomFormatter),
        _ => Arc::new(openai::OpenAiFormatter),
    }
}

/// 跨 Provider 剧本格式导出（自描述 + provider 投影）。
pub fn to_json(script: &Script, provider: &str) -> Result<serde_json::Value> {
    match provider {
        "anthropic" => anthropic::to_json(script),
        "custom" => custom::to_json(script),
        _ => openai::to_json(script),
    }
}

/// 跨 Provider 剧本格式导入。
pub fn from_json(value: &serde_json::Value, provider: &str) -> Result<Script> {
    match provider {
        "anthropic" => anthropic::from_json(value),
        "custom" => custom::from_json(value),
        _ => openai::from_json(value),
    }
}

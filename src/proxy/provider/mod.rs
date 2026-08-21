//! Provider API 适配。

pub mod anthropic;
pub mod config;
pub mod openai;
mod sse;

use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures::Stream;

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::Result;

pub use config::*;

pub type BoxStream<T> = Pin<Box<dyn Stream<Item = T> + Send>>;

pub struct ProviderStream {
    pub events: BoxStream<Result<SseEvent>>,
}

#[async_trait]
pub trait ProviderAdapter: Send + Sync {
    fn name(&self) -> &str;
    async fn stream_chat(&self, body: serde_json::Value) -> Result<ProviderStream>;
}

pub struct ProviderRegistry {
    adapters: Vec<Arc<dyn ProviderAdapter>>,
}

impl ProviderRegistry {
    pub fn new(cfg: &ProviderConfig) -> Result<Self> {
        let adapter = create_adapter(cfg)?;
        Ok(Self {
            adapters: vec![adapter],
        })
    }

    pub fn select(&self, name: &str) -> Result<Arc<dyn ProviderAdapter>> {
        self.adapters
            .iter()
            .find(|a| a.name() == name)
            .cloned()
            .ok_or_else(|| {
                crate::common::helpers::error::Error::Unsupported(format!("provider {name}"))
            })
    }
}

pub fn create_adapter(cfg: &ProviderConfig) -> Result<Arc<dyn ProviderAdapter>> {
    let key = std::env::var(&cfg.api_key_env).map_err(|_| {
        crate::common::helpers::error::Error::Invalid(format!("env {} not set", cfg.api_key_env))
    })?;
    match cfg.provider.as_str() {
        "anthropic" => Ok(Arc::new(anthropic::AnthropicAdapter::new(cfg, key))),
        _ => Ok(Arc::new(openai::OpenAICompatibleAdapter::new(cfg, key))),
    }
}

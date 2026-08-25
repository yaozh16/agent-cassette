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
use crate::upstream::{ResolvedUpstream, UpstreamKind};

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

pub fn create_adapter(upstream: &ResolvedUpstream) -> Arc<dyn ProviderAdapter> {
    let config = ProviderConfig {
        provider: upstream.id.clone(),
        model: upstream.model.clone(),
        api_base: upstream.base_url.clone(),
        api_key_env: String::new(),
    };
    match upstream.kind {
        UpstreamKind::Anthropic => Arc::new(anthropic::AnthropicAdapter::new(
            &config,
            upstream.credential().to_owned(),
        )),
        UpstreamKind::OpenaiCompatible => Arc::new(openai::OpenAICompatibleAdapter::new(
            &config,
            upstream.credential().to_owned(),
        )),
    }
}

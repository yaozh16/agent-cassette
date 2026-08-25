use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};

use super::config::ProviderConfig;
use super::{ProviderAdapter, ProviderStream};

/// OpenAI 兼容协议适配器。
pub struct OpenAICompatibleAdapter {
    name: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl OpenAICompatibleAdapter {
    pub fn new(cfg: &ProviderConfig, api_key: String) -> Self {
        Self {
            name: cfg.provider.clone(),
            base_url: cfg.api_base.trim_end_matches('/').to_string(),
            api_key,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for OpenAICompatibleAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    async fn stream_chat(&self, mut body: serde_json::Value) -> Result<ProviderStream> {
        body["stream"] = serde_json::Value::Bool(true);
        if body.get("stream_options").is_none() {
            body["stream_options"] = serde_json::json!({"include_usage": true});
        }
        let url = format!("{}/chat/completions", self.base_url);
        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("send to {url}: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::Provider(format!("{status}: {text}")));
        }
        let events = sse_bytes_to_events(resp.bytes_stream());
        Ok(ProviderStream {
            events: Box::pin(events),
        })
    }
}

fn sse_bytes_to_events<S>(stream: S) -> impl Stream<Item = Result<SseEvent>> + Send
where
    S: Stream<Item = std::result::Result<Bytes, reqwest::Error>> + Send + 'static,
{
    super::sse::decode_frames(stream).map(|frame| {
        frame.map(|frame| SseEvent::data(frame.data.join("\n")).observed_at(frame.observed_at_us))
    })
}

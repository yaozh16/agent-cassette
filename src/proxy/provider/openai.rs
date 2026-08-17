use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};

use super::config::ProviderConfig;
use super::{ProviderAdapter, ProviderStream};

/// OpenAI 兼容协议适配器（dashscope 自建后端 / deepseek / openrouter / zhipu 等）。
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
    futures::stream::unfold(
        (Box::pin(stream), String::new(), Vec::<String>::new()),
        |(mut stream, mut buf, mut pending)| async move {
            loop {
                match stream.next().await {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        while let Some(pos) = buf.find('\n') {
                            let line = buf[..pos].trim_end_matches('\r').to_string();
                            buf.drain(..=pos);
                            if let Some(data) = line.strip_prefix("data:") {
                                let payload = data.trim();
                                if !payload.is_empty() {
                                    pending.push(payload.to_string());
                                }
                            } else if line.is_empty() && !pending.is_empty() {
                                let ev = Ok(SseEvent::data(pending.join("\n")));
                                pending.clear();
                                return Some((ev, (stream, buf, pending)));
                            }
                        }
                    }
                    Some(Err(e)) => {
                        return Some((
                            Err(Error::Provider(format!("provider stream: {e}"))),
                            (stream, buf, pending),
                        ));
                    }
                    None => {
                        if !pending.is_empty() {
                            let ev = Ok(SseEvent::data(pending.join("\n")));
                            pending.clear();
                            return Some((ev, (stream, buf, pending)));
                        }
                        return None;
                    }
                }
            }
        },
    )
}

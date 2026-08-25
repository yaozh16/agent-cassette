use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};

use super::config::ProviderConfig;
use super::{ProviderAdapter, ProviderStream};

/// Anthropic Messages API 适配：请求转换为 Anthropic 格式，响应事件转换为 OpenAI 兼容 SSE chunk。
pub struct AnthropicAdapter {
    name: String,
    base_url: String,
    api_key: String,
    model: String,
    client: reqwest::Client,
}

impl AnthropicAdapter {
    pub fn new(cfg: &ProviderConfig, api_key: String) -> Self {
        Self {
            name: cfg.provider.clone(),
            base_url: cfg.api_base.trim_end_matches('/').to_string(),
            api_key,
            model: cfg.model.clone(),
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for AnthropicAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    async fn stream_chat(&self, body: serde_json::Value) -> Result<ProviderStream> {
        let anthropic_body = to_anthropic_body(&body, &self.model);
        let url = if self.base_url.ends_with("/v1") {
            format!("{}/messages", self.base_url)
        } else {
            format!("{}/v1/messages", self.base_url)
        };
        let resp = self
            .client
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&anthropic_body)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("send to {url}: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::Provider(format!("{status}: {text}")));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let events = anthropic_sse_to_openai(resp.bytes_stream(), id, self.model.clone());
        Ok(ProviderStream {
            events: Box::pin(events),
        })
    }
}

fn to_anthropic_body(body: &serde_json::Value, default_model: &str) -> serde_json::Value {
    let mut messages = Vec::new();
    let mut system = String::new();
    if let Some(arr) = body["messages"].as_array() {
        for m in arr {
            let role = m["role"].as_str().unwrap_or("user");
            let content = m["content"].as_str().unwrap_or("");
            if role == "system" {
                system.push_str(content);
            } else {
                messages.push(serde_json::json!({ "role": role, "content": content }));
            }
        }
    }
    let model = body["model"].as_str().unwrap_or(default_model);
    let max_tokens = body["max_tokens"].as_u64().unwrap_or(2048);
    let mut out = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "messages": messages
    });
    if !system.is_empty() {
        out["system"] = serde_json::Value::String(system);
    }
    out
}

fn anthropic_sse_to_openai<S>(
    stream: S,
    id: String,
    model: String,
) -> impl Stream<Item = Result<SseEvent>> + Send
where
    S: Stream<Item = std::result::Result<Bytes, reqwest::Error>> + Send + 'static,
{
    super::sse::decode_frames(stream).filter_map(move |frame| {
        let id = id.clone();
        let model = model.clone();
        async move {
            match frame {
                Ok(frame) => {
                    let observed_at_us = frame.observed_at_us;
                    let event = frame.event?;
                    let payload = frame.data.join("\n");
                    convert_anthropic_event(&event, &payload, &id, &model)
                        .map(|event| Ok(event.observed_at(observed_at_us)))
                }
                Err(error) => Some(Err(error)),
            }
        }
    })
}

fn convert_anthropic_event(
    ev_name: &str,
    payload: &str,
    id: &str,
    model: &str,
) -> Option<SseEvent> {
    match ev_name {
        "content_block_delta" => {
            let v: serde_json::Value = serde_json::from_str(payload).ok()?;
            let text = v["delta"]["text"].as_str()?;
            Some(SseEvent::data(openai_chunk_json(
                id,
                model,
                Some(text.to_string()),
                None,
                None,
            )))
        }
        "message_delta" => {
            let v: serde_json::Value = serde_json::from_str(payload).ok()?;
            let stop = v["delta"]["stop_reason"].as_str();
            let output_tokens = v["usage"]["output_tokens"]
                .as_u64()
                .and_then(|value| u32::try_from(value).ok());
            match stop {
                Some("end_turn") | Some("stop_sequence") | Some("max_tokens") => {
                    Some(SseEvent::data(openai_chunk_json(
                        id,
                        model,
                        None,
                        Some("stop"),
                        output_tokens,
                    )))
                }
                _ => None,
            }
        }
        "message_stop" => Some(SseEvent::data("[DONE]")),
        _ => None,
    }
}

fn openai_chunk_json(
    id: &str,
    model: &str,
    content: Option<String>,
    finish: Option<&str>,
    output_tokens: Option<u32>,
) -> String {
    let mut delta = serde_json::Map::new();
    if let Some(c) = content {
        delta.insert("content".to_string(), serde_json::Value::String(c));
    }
    let mut choice = serde_json::Map::new();
    choice.insert("index".to_string(), serde_json::Value::from(0));
    choice.insert("delta".to_string(), serde_json::Value::Object(delta));
    if let Some(f) = finish {
        choice.insert(
            "finish_reason".to_string(),
            serde_json::Value::String(f.to_string()),
        );
    }
    let mut obj = serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": now_secs(),
        "model": model,
        "choices": [serde_json::Value::Object(choice)]
    });
    if let Some(output_tokens) = output_tokens {
        obj["usage"] = serde_json::json!({
            "completion_tokens": output_tokens
        });
    }
    serde_json::to_string(&obj).unwrap_or_default()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

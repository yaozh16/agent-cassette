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
        let url = format!("{}/v1/messages", self.base_url);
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
    futures::stream::unfold(
        (
            Box::pin(stream),
            String::new(),
            Option::<String>::None,
            id,
            model,
        ),
        |(mut stream, mut buf, mut event, id, model)| async move {
            loop {
                match stream.next().await {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        while let Some(pos) = buf.find('\n') {
                            let line = buf[..pos].trim_end_matches('\r').to_string();
                            buf.drain(..=pos);
                            if let Some(name) = line.strip_prefix("event:") {
                                event = Some(name.trim().to_string());
                            } else if let Some(data) = line.strip_prefix("data:") {
                                if let Some(ev_name) = event.take() {
                                    if let Some(sse) =
                                        convert_anthropic_event(&ev_name, data.trim(), &id, &model)
                                    {
                                        return Some((Ok(sse), (stream, buf, event, id, model)));
                                    }
                                }
                            }
                        }
                    }
                    Some(Err(e)) => {
                        return Some((
                            Err(Error::Provider(format!("anthropic stream: {e}"))),
                            (stream, buf, event, id, model),
                        ));
                    }
                    None => return None,
                }
            }
        },
    )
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
            )))
        }
        "message_delta" => {
            let v: serde_json::Value = serde_json::from_str(payload).ok()?;
            let stop = v["delta"]["stop_reason"].as_str();
            match stop {
                Some("end_turn") | Some("stop_sequence") | Some("max_tokens") => Some(
                    SseEvent::data(openai_chunk_json(id, model, None, Some("stop"))),
                ),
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
    let obj = serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": now_secs(),
        "model": model,
        "choices": [serde_json::Value::Object(choice)]
    });
    serde_json::to_string(&obj).unwrap_or_default()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

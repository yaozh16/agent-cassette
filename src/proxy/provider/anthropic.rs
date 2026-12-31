use std::collections::HashMap;

use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};

use super::config::ProviderConfig;
use super::{ProviderAdapter, ProviderStream};

/// Anthropic Messages API 适配：请求转换为 Anthropic 格式，响应事件转换为 OpenAI 兼容 SSE chunk。
///
/// 覆盖 system、工具声明、tool_use / tool_result、流式文本与工具参数增量。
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

/// OpenAI chat -> Anthropic Messages 请求体。
fn to_anthropic_body(body: &serde_json::Value, default_model: &str) -> serde_json::Value {
    let mut system_parts: Vec<String> = Vec::new();
    let mut messages: Vec<serde_json::Value> = Vec::new();
    if let Some(arr) = body["messages"].as_array() {
        for m in arr {
            let role = m["role"].as_str().unwrap_or("user");
            if role == "system" {
                push_text_content(&m["content"], &mut system_parts);
                continue;
            }
            match role {
                "assistant" => messages.push(assistant_to_anthropic(m)),
                "tool" => messages.push(tool_to_anthropic(m)),
                _ => messages.push(user_to_anthropic(m)),
            }
        }
    }
    let model = body["model"].as_str().unwrap_or(default_model);
    let max_tokens = body["max_tokens"].as_u64().unwrap_or(2048);
    let mut out = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "messages": messages,
    });
    if !system_parts.is_empty() {
        out["system"] = serde_json::Value::String(system_parts.join("\n\n"));
    }
    if let Some(temperature) = body["temperature"].as_f64() {
        out["temperature"] = serde_json::json!(temperature);
    }
    if let Some(stop) = body.get("stop") {
        out["stop_sequences"] = match stop {
            serde_json::Value::String(text) => serde_json::json!([text]),
            other => other.clone(),
        };
    }
    if let Some(tools) = body["tools"].as_array() {
        let converted: Vec<serde_json::Value> = tools
            .iter()
            .filter(|tool| tool["type"].as_str() == Some("function"))
            .filter_map(|tool| {
                let function = &tool["function"];
                let name = function["name"].as_str()?;
                let mut converted = serde_json::json!({ "name": name });
                if let Some(description) = function["description"].as_str() {
                    converted["description"] = serde_json::Value::String(description.to_string());
                }
                if let Some(parameters) = function.get("parameters") {
                    converted["input_schema"] = parameters.clone();
                }
                Some(converted)
            })
            .collect();
        if !converted.is_empty() {
            out["tools"] = serde_json::Value::Array(converted);
        }
    }
    out
}

fn push_text_content(content: &serde_json::Value, parts: &mut Vec<String>) {
    if let Some(text) = content.as_str() {
        parts.push(text.to_string());
        return;
    }
    if let Some(blocks) = content.as_array() {
        for block in blocks {
            if block["type"] == "text" {
                if let Some(text) = block["text"].as_str() {
                    parts.push(text.to_string());
                }
            }
        }
    }
}

fn user_to_anthropic(message: &serde_json::Value) -> serde_json::Value {
    let mut content: Vec<serde_json::Value> = Vec::new();
    let mut text_parts = Vec::new();
    if let Some(text) = message["content"].as_str() {
        text_parts.push(text.to_string());
    } else if let Some(blocks) = message["content"].as_array() {
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => {
                    if let Some(text) = block["text"].as_str() {
                        text_parts.push(text.to_string());
                    }
                }
                _ => content.push(block.clone()),
            }
        }
    }
    if !text_parts.is_empty() {
        content.push(serde_json::json!({ "type": "text", "text": text_parts.join("\n\n") }));
    }
    if content.is_empty() {
        serde_json::json!({ "role": "user", "content": "" })
    } else {
        serde_json::json!({ "role": "user", "content": content })
    }
}

fn assistant_to_anthropic(message: &serde_json::Value) -> serde_json::Value {
    let mut content: Vec<serde_json::Value> = Vec::new();
    let mut text_parts = Vec::new();
    if let Some(text) = message["content"].as_str() {
        text_parts.push(text.to_string());
    }
    if let Some(blocks) = message["content"].as_array() {
        for block in blocks {
            if block["type"] == "text" {
                if let Some(text) = block["text"].as_str() {
                    text_parts.push(text.to_string());
                }
            }
        }
    }
    if !text_parts.is_empty() {
        content.push(serde_json::json!({ "type": "text", "text": text_parts.join("\n\n") }));
    }
    if let Some(tool_calls) = message["tool_calls"].as_array() {
        for call in tool_calls {
            let id = call["id"].as_str().unwrap_or("toolu_unknown");
            let name = call["function"]["name"].as_str().unwrap_or("unknown");
            let arguments =
                serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or("{}"))
                    .unwrap_or_else(|_| serde_json::json!({}));
            content.push(serde_json::json!({
                "type": "tool_use",
                "id": id,
                "name": name,
                "input": arguments,
            }));
        }
    }
    serde_json::json!({ "role": "assistant", "content": content })
}

fn tool_to_anthropic(message: &serde_json::Value) -> serde_json::Value {
    let tool_use_id = message["tool_call_id"].as_str().unwrap_or("");
    let content = match message["content"].as_str() {
        Some(text) => text.to_string(),
        None => serde_json::to_string(&message["content"]).unwrap_or_default(),
    };
    serde_json::json!({
        "role": "user",
        "content": [
            {
                "type": "tool_result",
                "tool_use_id": tool_use_id,
                "content": content,
            }
        ],
    })
}

#[derive(Debug, Default)]
struct ConversionState {
    tool_block_to_index: HashMap<u32, u32>,
    next_tool_index: u32,
    input_tokens: u32,
    cache_read_input_tokens: u32,
    cache_creation_input_tokens: u32,
}

fn anthropic_sse_to_openai<S>(
    stream: S,
    id: String,
    model: String,
) -> impl Stream<Item = Result<SseEvent>> + Send
where
    S: Stream<Item = std::result::Result<Bytes, reqwest::Error>> + Send + 'static,
{
    let frames: futures::stream::BoxStream<'static, Result<super::sse::SseFrame>> =
        Box::pin(super::sse::decode_frames(stream));
    futures::stream::unfold(
        (frames, id, model, ConversionState::default()),
        |(mut frames, id, model, mut state)| async move {
            loop {
                match frames.next().await {
                    Some(Ok(frame)) => {
                        let Some(event_name) = frame.event else {
                            continue;
                        };
                        let payload = frame.data.join("\n");
                        let observed_at_us = frame.observed_at_us;
                        match convert_anthropic_event(
                            &event_name,
                            &payload,
                            &id,
                            &model,
                            &mut state,
                        ) {
                            Some(event) => {
                                return Some((
                                    Ok(event.observed_at(observed_at_us)),
                                    (frames, id, model, state),
                                ));
                            }
                            None => continue,
                        }
                    }
                    Some(Err(error)) => return Some((Err(error), (frames, id, model, state))),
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
    state: &mut ConversionState,
) -> Option<SseEvent> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    match ev_name {
        "message_start" => {
            let usage = &value["message"]["usage"];
            state.input_tokens = usage["input_tokens"].as_u64().unwrap_or(0) as u32;
            state.cache_read_input_tokens =
                usage["cache_read_input_tokens"].as_u64().unwrap_or(0) as u32;
            state.cache_creation_input_tokens =
                usage["cache_creation_input_tokens"].as_u64().unwrap_or(0) as u32;
            // 上游在 message_start 已给出输入侧 usage：立即下发一次 usage chunk，
            // 使下游 Anthropic 客户端能在 message_start 事件里读到真实 input_tokens。
            Some(SseEvent::data(openai_usage_chunk_json(
                id,
                model,
                None,
                state
                    .input_tokens
                    .saturating_add(state.cache_read_input_tokens)
                    .saturating_add(state.cache_creation_input_tokens),
                state.cache_read_input_tokens,
                usage["output_tokens"].as_u64().unwrap_or(0) as u32,
            )))
        }
        "content_block_start" => {
            let block_index = value["index"].as_u64()? as u32;
            if value["content_block"]["type"].as_str() == Some("tool_use") {
                let tool_index = state.next_tool_index;
                state.next_tool_index += 1;
                state.tool_block_to_index.insert(block_index, tool_index);
                let tool_id = value["content_block"]["id"]
                    .as_str()
                    .unwrap_or("toolu_unknown");
                let name = value["content_block"]["name"].as_str().unwrap_or("unknown");
                Some(SseEvent::data(openai_chunk_json(
                    id,
                    model,
                    None,
                    Some(serde_json::json!([{
                        "index": tool_index,
                        "id": tool_id,
                        "type": "function",
                        "function": { "name": name, "arguments": "" },
                    }])),
                    None,
                    None,
                )))
            } else {
                None
            }
        }
        "content_block_delta" => match value["delta"]["type"].as_str() {
            Some("text_delta") => {
                let text = value["delta"]["text"].as_str()?;
                Some(SseEvent::data(openai_chunk_json(
                    id,
                    model,
                    Some(text.to_string()),
                    None,
                    None,
                    None,
                )))
            }
            Some("input_json_delta") => {
                let block_index = value["index"].as_u64()? as u32;
                let tool_index = state.tool_block_to_index.get(&block_index).copied()?;
                let partial = value["delta"]["partial_json"].as_str()?;
                Some(SseEvent::data(openai_chunk_json(
                    id,
                    model,
                    None,
                    Some(serde_json::json!([{
                        "index": tool_index,
                        "function": { "arguments": partial },
                    }])),
                    None,
                    None,
                )))
            }
            _ => None,
        },
        "message_delta" => {
            let stop_reason = value["delta"]["stop_reason"].as_str();
            let output_tokens = value["usage"]["output_tokens"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok());
            let finish = match stop_reason {
                Some("tool_use") => Some("tool_calls"),
                Some("end_turn") | Some("stop_sequence") => Some("stop"),
                Some("max_tokens") => Some("length"),
                _ => None,
            };
            let prompt_tokens = state
                .input_tokens
                .saturating_add(state.cache_read_input_tokens)
                .saturating_add(state.cache_creation_input_tokens);
            Some(SseEvent::data(openai_usage_chunk_json(
                id,
                model,
                finish,
                prompt_tokens,
                state.cache_read_input_tokens,
                output_tokens.unwrap_or(0),
            )))
        }
        "message_stop" => Some(SseEvent::data("[DONE]")),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn openai_chunk_json(
    id: &str,
    model: &str,
    content: Option<String>,
    tool_calls: Option<serde_json::Value>,
    finish: Option<&str>,
    output_tokens: Option<u32>,
) -> String {
    let mut delta = serde_json::Map::new();
    if let Some(content) = content {
        delta.insert("content".to_string(), serde_json::Value::String(content));
    }
    if let Some(tool_calls) = tool_calls {
        delta.insert("tool_calls".to_string(), tool_calls);
    }
    let mut choice = serde_json::Map::new();
    choice.insert("index".to_string(), serde_json::Value::from(0));
    choice.insert("delta".to_string(), serde_json::Value::Object(delta));
    if let Some(finish) = finish {
        choice.insert(
            "finish_reason".to_string(),
            serde_json::Value::String(finish.to_string()),
        );
    }
    let mut obj = serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": now_secs(),
        "model": model,
        "choices": [serde_json::Value::Object(choice)],
    });
    if let Some(output_tokens) = output_tokens {
        obj["usage"] = serde_json::json!({
            "completion_tokens": output_tokens,
        });
    }
    serde_json::to_string(&obj).unwrap_or_default()
}

/// 构造带完整 usage 的 OpenAI 兼容 chunk（prompt/cached/completion）。
fn openai_usage_chunk_json(
    id: &str,
    model: &str,
    finish: Option<&str>,
    prompt_tokens: u32,
    cached_tokens: u32,
    completion_tokens: u32,
) -> String {
    let mut choice = serde_json::Map::new();
    choice.insert("index".to_string(), serde_json::Value::from(0));
    choice.insert(
        "delta".to_string(),
        serde_json::Value::Object(serde_json::Map::new()),
    );
    if let Some(finish) = finish {
        choice.insert(
            "finish_reason".to_string(),
            serde_json::Value::String(finish.to_string()),
        );
    }
    let obj = serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": now_secs(),
        "model": model,
        "choices": [serde_json::Value::Object(choice)],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens.saturating_add(completion_tokens),
            "prompt_tokens_details": { "cached_tokens": cached_tokens },
        },
    });
    serde_json::to_string(&obj).unwrap_or_default()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_openai_request_with_tools() {
        let body = serde_json::json!({
            "model": "GLM-5.3",
            "messages": [
                {"role": "system", "content": "be careful"},
                {"role": "user", "content": "read a.md"},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "call_1", "type": "function",
                     "function": {"name": "read_file", "arguments": "{\"path\":\"a.md\"}"}}
                ]},
                {"role": "tool", "tool_call_id": "call_1", "content": "file contents"}
            ],
            "tools": [
                {"type": "function", "function": {
                    "name": "read_file",
                    "description": "read",
                    "parameters": {"type": "object"}
                }}
            ]
        });
        let anthropic = to_anthropic_body(&body, "GLM-5.3");
        assert_eq!(anthropic["system"], "be careful");
        assert_eq!(anthropic["messages"][0]["role"], "user");
        let assistant = &anthropic["messages"][1];
        assert_eq!(assistant["content"][0]["type"], "tool_use");
        assert_eq!(assistant["content"][0]["name"], "read_file");
        let tool_result = &anthropic["messages"][2]["content"][0];
        assert_eq!(tool_result["type"], "tool_result");
        assert_eq!(tool_result["tool_use_id"], "call_1");
        assert_eq!(anthropic["tools"][0]["name"], "read_file");
    }

    #[test]
    fn converts_tool_use_events_to_openai_chunks() {
        let mut state = ConversionState::default();
        let event = convert_anthropic_event(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,
                "content_block":{"type":"tool_use","id":"toolu_1","name":"read_file","input":{}}}"#,
            "msg_1",
            "GLM-5.3",
            &mut state,
        )
        .expect("event");
        let value: serde_json::Value = serde_json::from_str(&event.data).expect("json chunk");
        assert_eq!(
            value["choices"][0]["delta"]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
        let event = convert_anthropic_event(
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,
                "delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}"#,
            "msg_1",
            "GLM-5.3",
            &mut state,
        )
        .expect("event");
        let value: serde_json::Value = serde_json::from_str(&event.data).expect("json chunk");
        assert_eq!(
            value["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"],
            "{\"path\":"
        );
    }

    #[test]
    fn emits_usage_with_cached_tokens_from_anthropic_messages() {
        let mut state = ConversionState::default();
        let start = convert_anthropic_event(
            "message_start",
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{
                "input_tokens":100,"cache_read_input_tokens":700,
                "cache_creation_input_tokens":200,"output_tokens":0}}}"#,
            "msg_1",
            "GLM-5.3",
            &mut state,
        )
        .expect("start usage chunk");
        // message_start 立即下发输入侧 usage，客户端才能在首事件拿到 input_tokens。
        let start_value: serde_json::Value = serde_json::from_str(&start.data).expect("json chunk");
        assert_eq!(start_value["usage"]["prompt_tokens"], 1000);
        assert_eq!(
            start_value["usage"]["prompt_tokens_details"]["cached_tokens"],
            700
        );
        let delta = convert_anthropic_event(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},
                "usage":{"output_tokens":42}}"#,
            "msg_1",
            "GLM-5.3",
            &mut state,
        )
        .expect("usage chunk");
        let value: serde_json::Value = serde_json::from_str(&delta.data).expect("json chunk");
        assert_eq!(value["usage"]["prompt_tokens"], 1000);
        assert_eq!(value["usage"]["completion_tokens"], 42);
        assert_eq!(value["usage"]["total_tokens"], 1042);
        assert_eq!(
            value["usage"]["prompt_tokens_details"]["cached_tokens"],
            700
        );
    }
}

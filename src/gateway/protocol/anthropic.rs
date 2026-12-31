//! Anthropic Messages 客户端协议支持。
//!
//! gateway 内部统一使用 OpenAI 兼容 chat 请求/SSE。为了让 Anthropic 协议 agent
//! （POST /v1/messages）接入并复用录制/转发链路，本模块做两层转换：
//!   1. Anthropic Messages 请求 -> OpenAI chat 请求（进入内部链路与录制）；
//!   2. OpenAI 响应（SSE chunk / 非流式 JSON）-> Anthropic Messages SSE / JSON。

use std::collections::HashMap;

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};

/// 把 Anthropic Messages 请求体转成 OpenAI chat 请求体。
pub fn request_to_openai(body: &serde_json::Value) -> Result<serde_json::Value> {
    if !body.is_object() {
        return Err(Error::Invalid(
            "anthropic request body must be an object".into(),
        ));
    }
    let model = body
        .get("model")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| Error::Invalid("anthropic request missing string model".into()))?;
    let messages = body
        .get("messages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| Error::Invalid("anthropic request missing messages array".into()))?;

    let mut openai_messages: Vec<serde_json::Value> = Vec::new();
    let mut system_parts: Vec<String> = Vec::new();
    collect_top_system(body, &mut system_parts);
    for message in messages {
        if !message.is_object() {
            return Err(Error::Invalid("anthropic message must be an object".into()));
        }
        let role = message["role"].as_str().unwrap_or("user");
        if role == "system" {
            collect_system_text(message, &mut system_parts);
            continue;
        }
        match message["content"].as_str() {
            Some(text) => openai_messages.push(serde_json::json!({
                "role": map_role(role),
                "content": text,
            })),
            None => convert_content_blocks(role, &message["content"], &mut openai_messages)?,
        }
    }

    let mut out = serde_json::Map::new();
    out.insert("model".into(), serde_json::Value::String(model.to_string()));
    out.insert(
        "stream".into(),
        serde_json::Value::Bool(body["stream"].as_bool().unwrap_or(false)),
    );
    let mut final_messages = Vec::new();
    if !system_parts.is_empty() {
        final_messages.push(serde_json::json!({
            "role": "system",
            "content": system_parts.join("\n\n"),
        }));
    }
    final_messages.extend(openai_messages);
    out.insert("messages".into(), serde_json::Value::Array(final_messages));

    for key in ["max_tokens", "temperature", "top_p"] {
        if let Some(value) = body.get(key) {
            out.insert(key.to_string(), value.clone());
        }
    }
    if let Some(value) = body.get("stop_sequences") {
        out.insert("stop".into(), value.clone());
    }
    if let Some(value) = body.get("tools") {
        out.insert("tools".into(), convert_tools(value)?);
    }
    if let Some(value) = body.get("tool_choice") {
        out.insert("tool_choice".into(), convert_tool_choice(value)?);
    }
    Ok(serde_json::Value::Object(out))
}

fn collect_top_system(body: &serde_json::Value, parts: &mut Vec<String>) {
    match body["system"].as_str() {
        Some(text) => parts.push(text.to_string()),
        None => {
            if let Some(blocks) = body["system"].as_array() {
                for block in blocks {
                    if block["type"] == "text" {
                        if let Some(text) = block["text"].as_str() {
                            parts.push(text.to_string());
                        }
                    }
                }
            }
        }
    }
}

fn map_role(role: &str) -> &'static str {
    match role {
        "assistant" => "assistant",
        "tool" => "tool",
        _ => "user",
    }
}

fn collect_system_text(message: &serde_json::Value, parts: &mut Vec<String>) {
    match message["content"].as_str() {
        Some(text) => parts.push(text.to_string()),
        None => {
            if let Some(blocks) = message["content"].as_array() {
                for block in blocks {
                    if block["type"] == "text" {
                        if let Some(text) = block["text"].as_str() {
                            parts.push(text.to_string());
                        }
                    }
                }
            }
        }
    }
}

fn convert_content_blocks(
    role: &str,
    content: &serde_json::Value,
    out: &mut Vec<serde_json::Value>,
) -> Result<()> {
    let blocks = content
        .as_array()
        .ok_or_else(|| Error::Invalid("anthropic content must be string or array".into()))?;
    if role == "assistant" {
        let mut text_parts: Vec<String> = Vec::new();
        let mut tool_calls: Vec<serde_json::Value> = Vec::new();
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => {
                    if let Some(text) = block["text"].as_str() {
                        text_parts.push(text.to_string());
                    }
                }
                Some("tool_use") => {
                    tool_calls.push(serde_json::json!({
                        "id": block["id"].as_str().unwrap_or("toolu_unknown"),
                        "type": "function",
                        "function": {
                            "name": block["name"].as_str().unwrap_or("unknown"),
                            "arguments": compact_json(&block["input"]),
                        },
                    }));
                }
                _ => {}
            }
        }
        let text = text_parts.join("\n\n");
        if tool_calls.is_empty() {
            out.push(serde_json::json!({ "role": "assistant", "content": text }));
        } else {
            out.push(serde_json::json!({
                "role": "assistant",
                "content": if text.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(text) },
                "tool_calls": tool_calls,
            }));
        }
        return Ok(());
    }

    let mut pending_text: Vec<String> = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => {
                if let Some(text) = block["text"].as_str() {
                    pending_text.push(text.to_string());
                }
            }
            Some("tool_result") => {
                if !pending_text.is_empty() {
                    out.push(serde_json::json!({
                        "role": "user",
                        "content": pending_text.join("\n\n"),
                    }));
                    pending_text.clear();
                }
                out.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": block["tool_use_id"].as_str().unwrap_or(""),
                    "content": tool_result_content(block),
                }));
            }
            _ => {}
        }
    }
    if !pending_text.is_empty() {
        out.push(serde_json::json!({
            "role": "user",
            "content": pending_text.join("\n\n"),
        }));
    }
    Ok(())
}

fn tool_result_content(block: &serde_json::Value) -> serde_json::Value {
    if let Some(text) = block["content"].as_str() {
        return serde_json::Value::String(text.to_string());
    }
    if let Some(blocks) = block["content"].as_array() {
        let parts: Vec<String> = blocks
            .iter()
            .filter(|part| part["type"] == "text")
            .filter_map(|part| part["text"].as_str().map(str::to_string))
            .collect();
        if !parts.is_empty() {
            return serde_json::Value::String(parts.join("\n\n"));
        }
    }
    serde_json::Value::String(String::new())
}

fn convert_tools(value: &serde_json::Value) -> Result<serde_json::Value> {
    let tools = value
        .as_array()
        .ok_or_else(|| Error::Invalid("tools must be an array".into()))?;
    let mut out = Vec::new();
    for tool in tools {
        let name = tool["name"]
            .as_str()
            .ok_or_else(|| Error::Invalid("anthropic tool missing name".into()))?;
        let mut function = serde_json::Map::new();
        function.insert("name".into(), serde_json::Value::String(name.to_string()));
        if let Some(description) = tool["description"].as_str() {
            function.insert(
                "description".into(),
                serde_json::Value::String(description.to_string()),
            );
        }
        if let Some(schema) = tool.get("input_schema") {
            function.insert("parameters".into(), schema.clone());
        }
        out.push(serde_json::json!({
            "type": "function",
            "function": serde_json::Value::Object(function),
        }));
    }
    Ok(serde_json::Value::Array(out))
}

fn convert_tool_choice(value: &serde_json::Value) -> Result<serde_json::Value> {
    if let Some(text) = value.as_str() {
        return match text {
            "auto" | "none" | "any" | "required" => Ok(value.clone()),
            _ => Err(Error::Invalid(format!(
                "unsupported anthropic tool_choice: {text}"
            ))),
        };
    }
    if value.get("type").is_some() && value.get("name").is_some() {
        return Ok(serde_json::json!({
            "type": "function",
            "function": { "name": value["name"] },
        }));
    }
    Err(Error::Invalid("unsupported anthropic tool_choice".into()))
}

fn compact_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string())
}

/// 累积 OpenAI 响应并输出 Anthropic SSE/JSON 的结构化状态。
#[derive(Debug, Default)]
pub struct AnthropicSseBuilder {
    started: bool,
    finished: bool,
    message_id: String,
    model: String,
    next_block_index: u32,
    // 文本块累积：index -> text
    text_blocks: HashMap<u32, String>,
    // tool_use 块：openai tool index -> (content block index, id, name, partial json)
    tool_open: HashMap<u32, (u32, String, String, String)>,
    tool_results: Vec<(u32, String, String, String)>,
    text_open_index: Option<u32>,
    stop_reason: Option<String>,
    prompt_tokens: u32,
    cached_tokens: u32,
    output_tokens: u32,
}

impl AnthropicSseBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// 处理一条 OpenAI chunk（`data: ` 后的 JSON；`[DONE]` 表示结束）。
    pub fn on_openai_data(&mut self, data: &str) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if data.trim() == "[DONE]" {
            events.extend(self.finish_events());
            return events;
        }
        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(data) else {
            return events;
        };
        self.observe_usage(&chunk);
        if !self.started {
            self.started = true;
            self.message_id = chunk["id"].as_str().unwrap_or("msg_unknown").to_string();
            self.model = chunk["model"].as_str().unwrap_or_default().to_string();
            events.push(self.message_start_event());
        }
        for choice in chunk["choices"].as_array().cloned().unwrap_or_default() {
            let delta = &choice["delta"];
            if let Some(text) = delta["content"].as_str() {
                if !text.is_empty() {
                    self.ensure_text_block_open(&mut events);
                    let index = self.text_open_index.expect("text block index");
                    self.text_blocks
                        .entry(index)
                        .and_modify(|cur| cur.push_str(text))
                        .or_insert_with(|| text.to_string());
                    events.push(text_delta_event(index, text));
                }
            }
            if let Some(tool_calls) = delta["tool_calls"].as_array() {
                self.close_text_block_if_open(&mut events);
                for call in tool_calls {
                    let Some(tool_index) = call["index"].as_u64() else {
                        continue;
                    };
                    let tool_index = tool_index as u32;
                    let id = call["id"].as_str().unwrap_or_default().to_string();
                    let name = call["function"]["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    if !self.tool_open.contains_key(&tool_index) {
                        let block_index = self.next_block_index;
                        self.next_block_index += 1;
                        self.tool_open.insert(
                            tool_index,
                            (block_index, id.clone(), name.clone(), String::new()),
                        );
                        events.push(tool_use_start_event(block_index, &id, &name));
                    }
                    if let Some(arguments) = call["function"]["arguments"].as_str() {
                        if !arguments.is_empty() {
                            let entry = self.tool_open.get_mut(&tool_index).expect("tool entry");
                            entry.3.push_str(arguments);
                            events.push(input_json_delta_event(entry.0, arguments));
                        }
                    }
                }
            }
            if let Some(finish) = choice["finish_reason"].as_str() {
                if !finish.is_empty() {
                    self.stop_reason = Some(finish.to_string());
                    if !self.finished {
                        events.extend(self.finish_events());
                    }
                }
            }
        }
        events
    }

    /// 采集 usage：每个 chunk 都刷新，不依赖 usage 出现的位置。
    ///
    /// Anthropic 上游路径下 usage 出现在流末尾（message_delta），只按首个 chunk 采集会拿不到值；
    /// prompt 与 cache_read 必须来自同一个 usage 对象，避免旧值残留。
    fn observe_usage(&mut self, chunk: &serde_json::Value) {
        let usage = &chunk["usage"];
        if let Some(tokens) = usage["prompt_tokens"].as_u64() {
            self.prompt_tokens = tokens as u32;
            self.cached_tokens = usage["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0) as u32;
        }
        if let Some(tokens) = usage["completion_tokens"].as_u64() {
            self.output_tokens = tokens as u32;
        }
    }

    /// Anthropic 语义的 usage：input_tokens 只含未命中缓存的输入，缓存命中单列。
    fn usage_json(&self) -> serde_json::Value {
        serde_json::json!({
            "input_tokens": self.prompt_tokens.saturating_sub(self.cached_tokens),
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": self.cached_tokens,
            "output_tokens": self.output_tokens,
        })
    }

    /// 所有 chunk 消费完后调用（或输入为 [DONE] 时内部调用）。
    pub fn finish_events(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if self.finished {
            return events;
        }
        self.finished = true;
        self.close_text_block_if_open(&mut events);
        let tool_indexes: Vec<u32> = self.tool_open.keys().copied().collect();
        for tool_index in tool_indexes {
            if let Some((block_index, id, name, partial)) = self.tool_open.remove(&tool_index) {
                self.tool_results.push((block_index, id, name, partial));
                events.push(block_stop_event(block_index));
            }
        }
        let stop_reason = match self.stop_reason.as_deref() {
            Some("tool_calls") => "tool_use",
            Some("length") => "max_tokens",
            Some("content_filter") => "refusal",
            _ => "end_turn",
        };
        events.push(message_delta_event(stop_reason, self.usage_json()));
        events.push(message_stop_event());
        events
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// 构造非流式 JSON 响应的 message。
    pub fn to_json_message(&self) -> serde_json::Value {
        let mut content = Vec::new();
        let mut blocks: Vec<(u32, serde_json::Value)> = Vec::new();
        for (index, text) in &self.text_blocks {
            blocks.push((*index, serde_json::json!({ "type": "text", "text": text })));
        }
        for (index, id, name, partial) in &self.tool_results {
            blocks.push((
                *index,
                serde_json::json!({
                    "type": "tool_use",
                    "id": id,
                    "name": name,
                    "input": parse_partial_json(partial),
                }),
            ));
        }
        for (_, (index, id, name, partial)) in &self.tool_open {
            blocks.push((
                *index,
                serde_json::json!({
                    "type": "tool_use",
                    "id": id,
                    "name": name,
                    "input": parse_partial_json(partial),
                }),
            ));
        }
        blocks.sort_by_key(|(index, _)| *index);
        content.extend(blocks.into_iter().map(|(_, value)| value));
        let stop_reason = match self.stop_reason.as_deref() {
            Some("tool_calls") => "tool_use",
            Some("length") => "max_tokens",
            Some("content_filter") => "refusal",
            _ => "end_turn",
        };
        serde_json::json!({
            "id": if self.message_id.is_empty() { "msg_unknown" } else { &self.message_id },
            "type": "message",
            "role": "assistant",
            "model": self.model,
            "content": content,
            "stop_reason": stop_reason,
            "stop_sequence": null,
            "usage": self.usage_json(),
        })
    }

    fn message_start_event(&self) -> SseEvent {
        event(
            "message_start",
            serde_json::json!({
                "type": "message_start",
                "message": {
                    "id": if self.message_id.is_empty() { "msg_unknown" } else { &self.message_id },
                    "type": "message",
                    "role": "assistant",
                    "model": self.model,
                    "content": [],
                    "stop_reason": null,
                    "stop_sequence": null,
                    "usage": self.usage_json(),
                },
            }),
        )
    }

    fn ensure_text_block_open(&mut self, events: &mut Vec<SseEvent>) {
        if self.text_open_index.is_none() {
            let index = self.next_block_index;
            self.next_block_index += 1;
            self.text_open_index = Some(index);
            self.text_blocks.insert(index, String::new());
            events.push(text_block_start_event(index));
        }
    }

    fn close_text_block_if_open(&mut self, events: &mut Vec<SseEvent>) {
        if let Some(index) = self.text_open_index.take() {
            events.push(block_stop_event(index));
        }
    }
}

fn parse_partial_json(partial: &str) -> serde_json::Value {
    serde_json::from_str(partial).unwrap_or_else(|_| serde_json::json!({ "raw": partial }))
}

fn event(name: &str, data: serde_json::Value) -> SseEvent {
    SseEvent::data(serde_json::to_string(&data).unwrap_or_default()).with_event(name)
}

fn text_block_start_event(index: u32) -> SseEvent {
    event(
        "content_block_start",
        serde_json::json!({
            "type": "content_block_start",
            "index": index,
            "content_block": { "type": "text", "text": "" },
        }),
    )
}

fn tool_use_start_event(index: u32, id: &str, name: &str) -> SseEvent {
    event(
        "content_block_start",
        serde_json::json!({
            "type": "content_block_start",
            "index": index,
            "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} },
        }),
    )
}

fn text_delta_event(index: u32, text: &str) -> SseEvent {
    event(
        "content_block_delta",
        serde_json::json!({
            "type": "content_block_delta",
            "index": index,
            "delta": { "type": "text_delta", "text": text },
        }),
    )
}

fn input_json_delta_event(index: u32, partial: &str) -> SseEvent {
    event(
        "content_block_delta",
        serde_json::json!({
            "type": "content_block_delta",
            "index": index,
            "delta": { "type": "input_json_delta", "partial_json": partial },
        }),
    )
}

fn block_stop_event(index: u32) -> SseEvent {
    event(
        "content_block_stop",
        serde_json::json!({ "type": "content_block_stop", "index": index }),
    )
}

fn message_delta_event(stop_reason: &str, usage: serde_json::Value) -> SseEvent {
    event(
        "message_delta",
        serde_json::json!({
            "type": "message_delta",
            "delta": { "stop_reason": stop_reason, "stop_sequence": null },
            "usage": usage,
        }),
    )
}

fn message_stop_event() -> SseEvent {
    event(
        "message_stop",
        serde_json::json!({ "type": "message_stop" }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_basic_request() {
        let body = serde_json::json!({
            "model": "GLM-5.3",
            "max_tokens": 32,
            "stream": true,
            "system": "You are helpful.",
            "messages": [{"role": "user", "content": "hi"}],
        });
        let openai = request_to_openai(&body).unwrap();
        assert_eq!(openai["model"], "GLM-5.3");
        assert_eq!(openai["messages"][0]["role"], "system");
        assert_eq!(openai["messages"][1]["role"], "user");
        assert_eq!(openai["stream"], true);
    }

    #[test]
    fn converts_tool_result_and_tool_use() {
        let body = serde_json::json!({
            "model": "GLM-5.3",
            "messages": [
                {
                    "role": "assistant",
                    "content": [
                        {"type": "text", "text": "let me check"},
                        {"type": "tool_use", "id": "toolu_1", "name": "read_file",
                         "input": {"path": "a.md"}}
                    ]
                },
                {
                    "role": "user",
                    "content": [
                        {"type": "tool_result", "tool_use_id": "toolu_1", "content": "content-ok"}
                    ]
                }
            ],
            "tools": [{"name": "read_file", "description": "read", "input_schema": {"type": "object"}}]
        });
        let openai = request_to_openai(&body).unwrap();
        let assistant = &openai["messages"][0];
        assert_eq!(assistant["role"], "assistant");
        assert_eq!(assistant["tool_calls"][0]["id"], "toolu_1");
        assert_eq!(assistant["tool_calls"][0]["function"]["name"], "read_file");
        let tool = &openai["messages"][1];
        assert_eq!(tool["role"], "tool");
        assert_eq!(tool["tool_call_id"], "toolu_1");
        assert_eq!(openai["tools"][0]["function"]["name"], "read_file");
    }

    #[test]
    fn builds_text_sse() {
        let mut builder = AnthropicSseBuilder::new();
        let events = builder.on_openai_data(
            r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","model":"GLM-5.3",
                "choices":[{"index":0,"delta":{"content":"你"}}]}"#,
        );
        assert_eq!(events[0].event.as_deref(), Some("message_start"));
        assert_eq!(events[1].event.as_deref(), Some("content_block_start"));
        assert_eq!(events[2].event.as_deref(), Some("content_block_delta"));
        let events = builder.on_openai_data(
            r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","model":"GLM-5.3",
                "choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#,
        );
        assert!(events
            .iter()
            .any(|e| e.event.as_deref() == Some("content_block_stop")));
        assert!(events
            .iter()
            .any(|e| e.event.as_deref() == Some("message_stop")));
    }

    #[test]
    fn builds_tool_sse_and_json() {
        let mut builder = AnthropicSseBuilder::new();
        builder.on_openai_data(
            r#"{"id":"chatcmpl-2","object":"chat.completion.chunk","model":"GLM-5.3",
                "choices":[{"index":0,"delta":{"tool_calls":[
                    {"index":0,"id":"call_1","type":"function",
                     "function":{"name":"read_file","arguments":""}}]}}]}"#,
        );
        builder.on_openai_data(
            r#"{"id":"chatcmpl-2","object":"chat.completion.chunk","model":"GLM-5.3",
                "choices":[{"index":0,"delta":{"tool_calls":[
                    {"index":0,"function":{"arguments":"{\"path\":"}}]}}]}"#,
        );
        let final_chunk = serde_json::json!({
            "id": "chatcmpl-2",
            "object": "chat.completion.chunk",
            "model": "GLM-5.3",
            "choices": [{
                "index": 0,
                "delta": {"tool_calls": [
                    {"index": 0, "function": {"arguments": "\"a.md\"}"}}
                ]},
                "finish_reason": "tool_calls"
            }],
        })
        .to_string();
        let events = builder.on_openai_data(&final_chunk);
        assert!(events
            .iter()
            .any(|e| e.event.as_deref() == Some("content_block_stop")));
        let message = builder.to_json_message();
        assert_eq!(message["content"][0]["type"], "tool_use");
        assert_eq!(message["content"][0]["name"], "read_file");
        assert_eq!(message["stop_reason"], "tool_use");
    }

    #[test]
    fn reports_usage_from_trailing_chunk() {
        let mut builder = AnthropicSseBuilder::new();
        builder.on_openai_data(
            r#"{"id":"chatcmpl-3","object":"chat.completion.chunk","model":"GLM-5.3",
                "choices":[{"index":0,"delta":{"content":"hi"}}]}"#,
        );
        // usage 在流末尾才到达；prompt 含缓存部分，cache_read 需要单独列给 Anthropic 客户端。
        let usage_chunk = serde_json::json!({
            "id": "chatcmpl-3",
            "object": "chat.completion.chunk",
            "model": "GLM-5.3",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
            "usage": {
                "prompt_tokens": 1440,
                "completion_tokens": 26,
                "total_tokens": 1466,
                "prompt_tokens_details": {"cached_tokens": 1280},
            },
        })
        .to_string();
        let events = builder.on_openai_data(&usage_chunk);
        let delta = events
            .iter()
            .find(|event| event.event.as_deref() == Some("message_delta"))
            .expect("message_delta");
        let delta_value: serde_json::Value = serde_json::from_str(&delta.data).expect("json delta");
        assert_eq!(delta_value["usage"]["input_tokens"], 160);
        assert_eq!(delta_value["usage"]["cache_read_input_tokens"], 1280);
        assert_eq!(delta_value["usage"]["cache_creation_input_tokens"], 0);
        assert_eq!(delta_value["usage"]["output_tokens"], 26);

        let message = builder.to_json_message();
        assert_eq!(message["usage"]["input_tokens"], 160);
        assert_eq!(message["usage"]["cache_read_input_tokens"], 1280);
        assert_eq!(message["usage"]["output_tokens"], 26);
    }

    #[test]
    fn reports_usage_from_chunk_without_choices() {
        let mut builder = AnthropicSseBuilder::new();
        builder.on_openai_data(
            r#"{"id":"chatcmpl-4","object":"chat.completion.chunk","model":"GLM-5.3","choices":[]}"#,
        );
        builder.on_openai_data(
            r#"{"id":"chatcmpl-4","object":"chat.completion.chunk","model":"GLM-5.3","choices":[],
                "usage":{"prompt_tokens":100,"completion_tokens":7,
                         "prompt_tokens_details":{"cached_tokens":40}}}"#,
        );
        let events = builder.finish_events();
        let delta = events
            .iter()
            .find(|event| event.event.as_deref() == Some("message_delta"))
            .expect("message_delta");
        let delta_value: serde_json::Value = serde_json::from_str(&delta.data).expect("json delta");
        assert_eq!(delta_value["usage"]["input_tokens"], 60);
        assert_eq!(delta_value["usage"]["cache_read_input_tokens"], 40);
        assert_eq!(delta_value["usage"]["output_tokens"], 7);
    }
}

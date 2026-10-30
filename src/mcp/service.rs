//! MCP 网关核心：录制帧配对与回放内容寻址匹配。
//!
//! 录制：shim 直通观测到的帧按 JSON-RPC id 配对成调用记录落带。
//! 回放：按（method, canonical params）内容寻址——tools/call 用工具名 +
//! canonical 参数，其余方法仅 method；同键多次调用 FIFO 顺序消费，
//! 队列耗尽后复用末条（内容寻址优先，重复调用不硬性失败）。
//! 未命中时合成 JSON-RPC error 响应（fail-loud，与 LLM 网关 on_miss=error
//! 语义一致）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::common::contracts::mcp::{
    McpCallRecord, McpFrameBatch, McpHttpMeta, McpReplayRequest, McpReplayResponse, McpToolCallKey,
};
use crate::common::helpers::error::{Error, Result};

use super::store::McpStore;

/// shim 上报帧中携带的 JSON-RPC 解析结果。
#[derive(Debug, Clone)]
struct ParsedFrame {
    id: Option<serde_json::Value>,
    method: Option<String>,
    params: serde_json::Value,
    is_response: bool,
    is_error: bool,
}

fn parse_frame(line: &str) -> Option<ParsedFrame> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let id = value.get("id").cloned();
    let method = value
        .get("method")
        .and_then(|m| m.as_str())
        .map(String::from);
    let params = value
        .get("params")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let is_response = method.is_none() && id.is_some();
    let is_error = value.get("error").is_some();
    Some(ParsedFrame {
        id,
        method,
        params,
        is_response,
        is_error,
    })
}

/// canonical JSON：对象键递归排序、紧凑序列化（内容寻址的稳定键）。
pub fn canonical_json(value: &serde_json::Value) -> String {
    fn normalize(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(map) => {
                let mut sorted = serde_json::Map::new();
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                for key in keys {
                    sorted.insert(key.clone(), normalize(&map[key]));
                }
                serde_json::Value::Object(sorted)
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(normalize).collect())
            }
            other => other.clone(),
        }
    }
    serde_json::to_string(&normalize(value)).unwrap_or_default()
}

fn call_key(record: &McpCallRecord) -> String {
    match &record.tool_call {
        Some(tool) => format!("tools/call:{}:{}", tool.tool_name, tool.canonical_args),
        None => record.method.clone(),
    }
}

#[derive(Default)]
struct SessionState {
    /// 待配对请求：JSON-RPC id（字符串化）→ (原文, method, params, observed_at)。
    pending: HashMap<String, (String, String, serde_json::Value, u64)>,
    /// 回放 FIFO 游标：匹配键 → 已消费条数。
    cursors: HashMap<String, usize>,
}

/// 录制上游：真实 MCP server endpoint 与其签发的 Mcp-Session-Id。
#[derive(Debug, Clone, Default)]
pub struct McpUpstream {
    pub url: String,
    pub session_id: Option<String>,
}

pub struct McpService {
    store: McpStore,
    /// recorded = 按录制时长回放；instant = 立即返回。
    replay_timing: String,
    sessions: Mutex<HashMap<String, SessionState>>,
    /// Streamable HTTP 录制转发目标（session → 上游）。
    upstreams: std::sync::RwLock<HashMap<String, McpUpstream>>,
}

impl McpService {
    pub fn new(store: McpStore, replay_timing: String) -> Arc<Self> {
        Arc::new(Self {
            store,
            replay_timing,
            sessions: Mutex::new(HashMap::new()),
            upstreams: std::sync::RwLock::new(HashMap::new()),
        })
    }

    pub fn store(&self) -> &McpStore {
        &self.store
    }

    pub fn replay_timing_is_instant(&self) -> bool {
        self.replay_timing == "instant"
    }

    pub fn set_upstream(&self, session_id: &str, url: String) -> Result<()> {
        self.upstreams.write().map_err(lock_poisoned)?.insert(
            session_id.to_string(),
            McpUpstream {
                url,
                session_id: None,
            },
        );
        Ok(())
    }

    pub fn get_upstream(&self, session_id: &str) -> Option<McpUpstream> {
        self.upstreams
            .read()
            .ok()
            .and_then(|map| map.get(session_id).cloned())
    }

    /// 上游签发 Mcp-Session-Id 后回填（后续转发自动携带）。
    pub fn set_upstream_session_id(&self, session_id: &str, upstream_session: String) {
        if let Ok(mut map) = self.upstreams.write() {
            if let Some(entry) = map.get_mut(session_id) {
                entry.session_id = Some(upstream_session);
            }
        }
    }

    pub fn clear_upstream(&self, session_id: &str) {
        if let Ok(mut map) = self.upstreams.write() {
            map.remove(session_id);
        }
    }

    /// 录制：帧批配对。请求入 pending，响应按 id 取出配对、落带；
    /// 响应中的 isError（MCP 语义）也计入 is_error。
    pub fn ingest_frames(&self, session_id: &str, batch: &McpFrameBatch) -> Result<usize> {
        let mut sessions = self.sessions.lock().map_err(lock_poisoned)?;
        let state = sessions.entry(session_id.to_string()).or_default();
        let mut completed = 0usize;
        for frame in &batch.frames {
            let Some(parsed) = parse_frame(&frame.line) else {
                continue;
            };
            match (&parsed.method, parsed.is_response) {
                (Some(_), false) => {
                    let Some(id) = &parsed.id else {
                        continue;
                    };
                    state.pending.insert(
                        id_key(id),
                        (
                            frame.line.clone(),
                            parsed.method.clone().unwrap_or_default(),
                            parsed.params.clone(),
                            frame.observed_at_us,
                        ),
                    );
                }
                (None, true) => {
                    let Some(id) = &parsed.id else {
                        continue;
                    };
                    let Some((request_raw, method, params, started_at_us)) =
                        state.pending.remove(&id_key(id))
                    else {
                        continue;
                    };
                    let tool_call = if method == "tools/call" {
                        tool_call_key(&params)
                    } else {
                        None
                    };
                    let mcp_is_error = frame.line.contains("\"isError\":true")
                        || frame.line.contains("\"isError\": true");
                    let record = McpCallRecord {
                        method,
                        request_raw,
                        response_raw: frame.line.clone(),
                        started_at_us,
                        duration_us: frame.observed_at_us.saturating_sub(started_at_us),
                        tool_call,
                        is_error: parsed.is_error || mcp_is_error,
                        http: None,
                    };
                    self.store.append_call(session_id, &record)?;
                    completed += 1;
                }
                _ => {}
            }
        }
        Ok(completed)
    }

    /// Streamable HTTP 录制观测：请求入 pending（与 stdio 帧共用配对状态）。
    pub fn observe_http_request(&self, session_id: &str, request_raw: &str) -> Result<()> {
        let Some(parsed) = parse_frame(request_raw) else {
            return Ok(());
        };
        let (Some(method), false) = (&parsed.method, parsed.is_response) else {
            return Ok(());
        };
        let Some(id) = &parsed.id else {
            return Ok(());
        };
        let mut sessions = self.sessions.lock().map_err(lock_poisoned)?;
        sessions
            .entry(session_id.to_string())
            .or_default()
            .pending
            .insert(
                id_key(id),
                (
                    request_raw.to_string(),
                    method.clone(),
                    parsed.params,
                    now_us(),
                ),
            );
        Ok(())
    }

    /// Streamable HTTP 录制观测：响应按 id 配对落带，携带传输元数据
    /// （json / sse 事件序列）。
    pub fn observe_http_response(
        &self,
        session_id: &str,
        response_raw: &str,
        http: McpHttpMeta,
    ) -> Result<()> {
        let Some(parsed) = parse_frame(response_raw) else {
            return Ok(());
        };
        let Some(id) = &parsed.id else {
            return Ok(());
        };
        let mut sessions = self.sessions.lock().map_err(lock_poisoned)?;
        let Some((request_raw, method, params, started_at_us)) = sessions
            .entry(session_id.to_string())
            .or_default()
            .pending
            .remove(&id_key(id))
        else {
            return Ok(());
        };
        let tool_call = if method == "tools/call" {
            tool_call_key(&params)
        } else {
            None
        };
        let mcp_is_error =
            response_raw.contains("\"isError\":true") || response_raw.contains("\"isError\": true");
        // sse 形态的响应时延以首事件为准（首事件即请求→响应）。
        let duration_us = match http.events.first() {
            Some(first) => first.delay_ms * 1000,
            None => now_us().saturating_sub(started_at_us),
        };
        let record = McpCallRecord {
            method,
            request_raw,
            response_raw: response_raw.to_string(),
            started_at_us,
            duration_us,
            tool_call,
            is_error: parsed.is_error || mcp_is_error,
            http: Some(http),
        };
        self.store.append_call(session_id, &record)
    }

    /// 回放：按请求原文做内容寻址匹配，返回响应原文与录制时延。
    pub fn replay_call(
        &self,
        session_id: &str,
        request: &McpReplayRequest,
    ) -> Result<McpReplayResponse> {
        let Some(parsed) = parse_frame(&request.request_raw) else {
            return Err(Error::Invalid("invalid json-rpc request".into()));
        };
        let key = match (&parsed.method, &parsed.params) {
            (Some(method), params) if method == "tools/call" => {
                let tool = tool_call_key(params).ok_or_else(|| {
                    Error::Invalid("tools/call params missing name/arguments".into())
                })?;
                format!("tools/call:{}:{}", tool.tool_name, tool.canonical_args)
            }
            (Some(method), _) => method.clone(),
            _ => return Err(Error::Invalid("json-rpc request missing method".into())),
        };

        let calls = self.store.load_calls(session_id)?;
        let mut matching: VecDeque<&McpCallRecord> = calls
            .iter()
            .filter(|record| call_key(record) == key)
            .collect();
        if matching.is_empty() {
            let id = parsed
                .id
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into());
            return Ok(McpReplayResponse {
                response_raw: miss_response(&id, &key),
                delay_ms: 0,
                http: None,
            });
        }

        let mut sessions = self.sessions.lock().map_err(lock_poisoned)?;
        let state = sessions.entry(session_id.to_string()).or_default();
        let cursor = state.cursors.entry(key.clone()).or_insert(0);
        // FIFO 消费；耗尽后复用末条（重复调用不硬性失败）。
        if *cursor >= matching.len() {
            *cursor = matching.len().saturating_sub(1);
        }
        let record = matching[*cursor];
        *cursor += 1;

        let delay_ms = if self.replay_timing == "instant" {
            0
        } else {
            record.duration_us / 1000
        };
        Ok(McpReplayResponse {
            response_raw: record.response_raw.clone(),
            delay_ms,
            http: record.http.clone(),
        })
    }
}

fn tool_call_key(params: &serde_json::Value) -> Option<McpToolCallKey> {
    let name = params.get("name")?.as_str()?.to_string();
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    Some(McpToolCallKey {
        tool_name: name,
        canonical_args: canonical_json(&args),
    })
}

fn id_key(id: &serde_json::Value) -> String {
    match id {
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("s:{s}"),
        other => other.to_string(),
    }
}

fn miss_response(id: &str, key: &str) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": serde_json::from_str::<serde_json::Value>(id)
            .unwrap_or(serde_json::Value::Null),
        "error": {
            "code": -32003,
            "message": format!("mcp tape miss: {key}"),
        },
    })
    .to_string()
}

fn lock_poisoned<T>(_: T) -> Error {
    Error::Internal("mcp service lock poisoned".into())
}

fn now_us() -> u64 {
    use crate::common::helpers::time::{Clock, SystemClock};
    SystemClock.now_us()
}

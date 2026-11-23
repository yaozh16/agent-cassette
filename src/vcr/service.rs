use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use reqwest::redirect::Policy;

use crate::common::config::Config;
use crate::common::helpers::error::{Error, Result};
use crate::common::helpers::time::Clock;
use crate::gateway::telemetry::EdgeTelemetry;

use super::config::{VcrConfig, VcrMode, VcrPolicy, VcrUpstreamConfig};
use super::fingerprint;
use super::model::VcrEntry;
use super::store::{decode_body, encode_body, VcrStore};

/// 转发时剔除的逐跳头（reqwest 自行计算 content-length / 连接管理）。
const HOP_HEADERS: [&str; 6] = [
    "host",
    "content-length",
    "connection",
    "transfer-encoding",
    "keep-alive",
    "te",
];

/// 合成响应时不回放的头（axum 自行设置 content-length；chunked 编码由传输层决定）。
const SKIP_RESPONSE_HEADERS: [&str; 3] = ["content-length", "transfer-encoding", "connection"];

/// origin 超时的合成响应体（固定常量，录制/回放逐字节一致）。
const UPSTREAM_TIMEOUT_BODY: &str =
    r#"{"error":{"message":"vcr upstream timeout","source":"vcr"}}"#;
/// origin 不可达/中断的合成响应体（固定常量，录制/回放逐字节一致）。
const UPSTREAM_UNREACHABLE_BODY: &str =
    r#"{"error":{"message":"vcr upstream unreachable","source":"vcr"}}"#;

pub struct VcrService {
    config: VcrConfig,
    policy: RwLock<VcrPolicy>,
    store: VcrStore,
    client: reqwest::Client,
    telemetry: Arc<EdgeTelemetry>,
    /// 有序回放游标：(session, host, fingerprint) → 下一个待消费条目下标。
    /// 同 URL 多次录制（失败→重试成功、内容变化）按录制顺序复现；
    /// set_policy 切会话即清零（每轮回放从条目 0 开始）。
    replay_cursor: RwLock<HashMap<(String, String, String), usize>>,
}

impl VcrService {
    pub fn new(config: VcrConfig, telemetry: Arc<EdgeTelemetry>) -> Result<Self> {
        config.validate()?;
        let policy = VcrPolicy {
            mode: config.mode,
            session: config.session.clone(),
        };
        let store = VcrStore::open(&config.root)?;
        let client = reqwest::Client::builder()
            // 录制逐响应抄录：重定向本身作为一条 entry 入带（跟随后链路会丢失 30x 环节）
            .redirect(Policy::none())
            .build()
            .map_err(|e| Error::Internal(format!("vcr http client: {e}")))?;
        Ok(Self {
            config,
            policy: RwLock::new(policy),
            store,
            client,
            telemetry,
            replay_cursor: RwLock::new(HashMap::new()),
        })
    }

    /// 惰性构造（upstreams 为空 → middleware 不拦截任何流量）。
    /// Gateway::from_parts 的默认占位，bootstrap 经 with_vcr 替换。
    pub fn inert(telemetry: Arc<EdgeTelemetry>) -> Self {
        Self::new(VcrConfig::default(), telemetry).expect("inert vcr service")
    }

    pub fn config(&self) -> &VcrConfig {
        &self.config
    }

    pub fn policy(&self) -> Result<VcrPolicy> {
        self.policy
            .read()
            .map_err(|_| Error::Internal("vcr policy lock poisoned".into()))
            .map(|p| p.clone())
    }

    pub fn set_policy(&self, policy: VcrPolicy) -> Result<()> {
        policy.validate()?;
        {
            let mut guard = self
                .policy
                .write()
                .map_err(|_| Error::Internal("vcr policy lock poisoned".into()))?;
            guard.clone_from(&policy);
        }
        // 会话/模式切换 = 新一轮回放的开始：游标归零，条目从 0 重新消费。
        self.replay_cursor
            .write()
            .map_err(|_| Error::Internal("vcr replay cursor lock poisoned".into()))?
            .clear();
        Ok(())
    }

    /// Host 头是否命中 VCR 注册表（不命中则 middleware 放行给 LLM 路由）。
    pub fn upstream_for(&self, host: &str) -> Option<&VcrUpstreamConfig> {
        self.config.upstreams.get(host)
    }

    /// 列出某 session 的全部 VCR 条目（跨 host，按到达时刻升序；画像用）。
    pub fn session_entries(&self, session: &str) -> Result<Vec<(String, VcrEntry)>> {
        let mut out = Vec::new();
        for host in self.store.list_hosts(session)? {
            for entry in self.store.load(session, &host)? {
                out.push((host.clone(), entry));
            }
        }
        out.sort_by_key(|(_, entry)| entry.started_at_us);
        Ok(out)
    }

    /// 透明 MITM 主入口：录制转发+抄录；回放查带合成。
    pub async fn handle(
        &self,
        host: &str,
        method: Method,
        uri: axum::http::Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> Response {
        let policy = match self.policy() {
            Ok(policy) => policy,
            Err(error) => return vcr_error(StatusCode::INTERNAL_SERVER_ERROR, &error),
        };
        if policy.session.trim().is_empty() {
            return vcr_error(
                StatusCode::SERVICE_UNAVAILABLE,
                &Error::Invalid(
                    "vcr session not set; switch via PUT /internal/vcr/policy".to_string(),
                ),
            );
        }
        let path = uri.path().to_string();
        let query = uri.query().unwrap_or("").to_string();
        let fp = fingerprint::compute(method.as_str(), &path, &query, &body);
        let request_id = uuid::Uuid::new_v4().to_string();
        let detail = serde_json::json!({
            "host": host,
            "method": method.as_str(),
            "path": path,
            "fingerprint": fp,
        });
        let mode = policy.mode;
        let result = match mode {
            VcrMode::Record => {
                self.telemetry
                    .emit("vcr.record", "vcr", &policy.session, &request_id, detail);
                self.record(
                    &policy.session,
                    host,
                    method,
                    &path,
                    &query,
                    &headers,
                    body,
                    &fp,
                )
                .await
            }
            VcrMode::Replay => {
                self.telemetry
                    .emit("vcr.replay", "vcr", &policy.session, &request_id, detail);
                self.replay(&policy.session, host, &fp).await
            }
        };
        match result {
            Ok(response) => response,
            Err(error) => {
                let kind = match mode {
                    VcrMode::Replay => "vcr.miss",
                    VcrMode::Record => "vcr.error",
                };
                self.telemetry.emit(
                    kind,
                    "vcr",
                    &policy.session,
                    &request_id,
                    serde_json::json!({ "host": host, "error": error.to_string() }),
                );
                // on_miss=error：回放 miss 即失败，保证确定性验证不静默分叉
                vcr_error(StatusCode::BAD_GATEWAY, &error)
            }
        }
    }

    async fn record(
        &self,
        session: &str,
        host: &str,
        method: Method,
        path: &str,
        query: &str,
        headers: &HeaderMap,
        body: Bytes,
        fp: &str,
    ) -> Result<Response> {
        let upstream = self
            .upstream_for(host)
            .ok_or_else(|| Error::Invalid(format!("vcr upstream {host} not registered")))?;
        let url = if query.is_empty() {
            format!("{}{}", upstream.origin, path)
        } else {
            format!("{}{}?{}", upstream.origin, path, query)
        };
        let forward_method = reqwest::Method::from_bytes(method.as_str().as_bytes())
            .map_err(|e| Error::Invalid(format!("invalid method {:?}: {e}", method.as_str())))?;
        let mut forward = self.client.request(forward_method, &url);
        for (name, value) in headers.iter() {
            if HOP_HEADERS.contains(&name.as_str()) {
                continue;
            }
            if let Ok(value) = value.to_str() {
                forward = forward.header(name.as_str(), value);
            }
        }
        let started = Instant::now();
        let started_at_us = crate::common::helpers::time::SystemClock.now_us();
        let upstream_response = match forward
            // origin 超时须小于 agent 客户端 fetch 超时：网关先合成 504 落带，
            // 客户端才拿得到确定性的 504 而非自身超时文本（后者无法回放复现）。
            .timeout(Duration::from_millis(self.config.origin_timeout_ms))
            .body(reqwest::Body::from(body))
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                // origin 不可达/超时：失败本身录成固定体条目，回放逐字节复现。
                let (status, failure_body) = if error.is_timeout() {
                    (504, UPSTREAM_TIMEOUT_BODY)
                } else {
                    (502, UPSTREAM_UNREACHABLE_BODY)
                };
                let entry = self.failure_entry(
                    &method,
                    path,
                    query,
                    headers,
                    upstream.drop_request_headers.as_slice(),
                    fp,
                    status,
                    failure_body,
                    started.elapsed().as_millis() as u64,
                    started_at_us,
                );
                self.store.append(session, host, &entry)?;
                return Ok(synthesize(
                    status,
                    &entry.response_headers,
                    Bytes::from(failure_body.to_string()),
                ));
            }
        };
        let timing_ms = started.elapsed().as_millis() as u64;
        let status = upstream_response.status().as_u16();
        let mut response_headers: HashMap<String, String> = HashMap::new();
        for (name, value) in upstream_response.headers().iter() {
            let name = name.as_str();
            if SKIP_RESPONSE_HEADERS.contains(&name) {
                continue;
            }
            response_headers.insert(
                name.to_string(),
                String::from_utf8_lossy(value.as_bytes()).to_string(),
            );
        }
        let response_body = match upstream_response.bytes().await {
            Ok(body) => body,
            Err(_) => {
                // origin 中途断流：与不可达同构处理，杜绝可变错误文本入对话。
                let entry = self.failure_entry(
                    &method,
                    path,
                    query,
                    headers,
                    upstream.drop_request_headers.as_slice(),
                    fp,
                    502,
                    UPSTREAM_UNREACHABLE_BODY,
                    started.elapsed().as_millis() as u64,
                    started_at_us,
                );
                self.store.append(session, host, &entry)?;
                return Ok(synthesize(
                    502,
                    &entry.response_headers,
                    Bytes::from(UPSTREAM_UNREACHABLE_BODY.to_string()),
                ));
            }
        };
        // 脱敏后的请求头入带（authorization 默认剔除；请求体永不落盘）
        let mut request_headers: HashMap<String, String> = HashMap::new();
        for (name, value) in headers.iter() {
            let name = name.as_str();
            if HOP_HEADERS.contains(&name)
                || upstream.drop_request_headers.iter().any(|d| d == name)
            {
                continue;
            }
            request_headers.insert(
                name.to_string(),
                String::from_utf8_lossy(value.as_bytes()).to_string(),
            );
        }
        let entry = VcrEntry {
            fingerprint: fp.to_string(),
            method: method.as_str().to_string(),
            path: path.to_string(),
            query: query.to_string(),
            request_headers,
            status,
            response_headers,
            body_base64: encode_body(&response_body),
            timing_ms,
            started_at_us: Some(started_at_us),
        };
        self.store.append(session, host, &entry)?;
        Ok(synthesize(status, &entry.response_headers, response_body))
    }

    /// origin 失败的合成条目：与真实条目同构落盘，回放按指纹命中后逐字节复现失败。
    #[allow(clippy::too_many_arguments)]
    fn failure_entry(
        &self,
        method: &Method,
        path: &str,
        query: &str,
        headers: &HeaderMap,
        drop_request_headers: &[String],
        fp: &str,
        status: u16,
        failure_body: &str,
        timing_ms: u64,
        started_at_us: u64,
    ) -> VcrEntry {
        let mut request_headers: HashMap<String, String> = HashMap::new();
        for (name, value) in headers.iter() {
            let name = name.as_str();
            if HOP_HEADERS.contains(&name) || drop_request_headers.iter().any(|d| d == name) {
                continue;
            }
            request_headers.insert(
                name.to_string(),
                String::from_utf8_lossy(value.as_bytes()).to_string(),
            );
        }
        let mut response_headers: HashMap<String, String> = HashMap::new();
        response_headers.insert("content-type".to_string(), "application/json".to_string());
        VcrEntry {
            fingerprint: fp.to_string(),
            method: method.as_str().to_string(),
            path: path.to_string(),
            query: query.to_string(),
            request_headers,
            status,
            response_headers,
            body_base64: encode_body(failure_body.as_bytes()),
            timing_ms,
            started_at_us: Some(started_at_us),
        }
    }

    /// 回放：按录制顺序消费条目；先睡眠录制期的 origin 时延再合成响应。
    /// 时延保真与内容保真同级——否则回放会话的墙钟剖面失真，且并行
    /// 工具调用的完成顺序会与录制颠倒（VCR 秒供 vs 真实工具耗时）。
    async fn replay(&self, session: &str, host: &str, fp: &str) -> Result<Response> {
        let index = self.store.index(session, host)?;
        let entries = index
            .get(fp)
            .ok_or_else(|| Error::Invalid(format!("no vcr entry matched for host {host}")))?;
        let entry = self.consume_replay_entry(session, host, fp, entries)?;
        // 含合成 502/504 失败条目：录制时等多久，回放就复现多久
        tokio::time::sleep(Duration::from_millis(entry.timing_ms)).await;
        let body = decode_body(&entry.body_base64)?;
        Ok(synthesize(
            entry.status,
            &entry.response_headers,
            Bytes::from(body),
        ))
    }

    /// 有序消费：同 URL 多条目（失败→重试成功、内容变化）按录制顺序回放；
    /// 消费越界后饱和取末条（对话已在别处分叉时保持与旧语义一致的兜底）。
    fn consume_replay_entry<'a>(
        &self,
        session: &str,
        host: &str,
        fp: &str,
        entries: &'a [VcrEntry],
    ) -> Result<&'a VcrEntry> {
        let entry = entries
            .last()
            .ok_or_else(|| Error::Internal("vcr entry bucket empty".into()))?;
        if entries.len() <= 1 {
            return Ok(entry);
        }
        let key = (session.to_string(), host.to_string(), fp.to_string());
        let mut cursor = self
            .replay_cursor
            .write()
            .map_err(|_| Error::Internal("vcr replay cursor lock poisoned".into()))?;
        let next = cursor.entry(key).or_insert(0);
        let picked = &entries[(*next).min(entries.len() - 1)];
        if *next < entries.len() {
            *next += 1;
        }
        Ok(picked)
    }
}

/// 从 entry 数据合成响应（status/headers/body 全部还原录制原文）。
fn synthesize(status: u16, headers: &HashMap<String, String>, body: Bytes) -> Response {
    let mut builder = Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR));
    if let Some(map) = builder.headers_mut() {
        for (name, value) in headers {
            if SKIP_RESPONSE_HEADERS.contains(&name.as_str()) {
                continue;
            }
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                map.insert(name, value);
            }
        }
    }
    builder
        .body(axum::body::Body::from(body))
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(axum::body::Body::empty())
                .expect("static response")
        })
}

fn vcr_error(status: StatusCode, error: &Error) -> Response {
    let body = serde_json::json!({ "error": { "message": error.to_string(), "source": "vcr" } });
    (
        status,
        [(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("application/json"),
        )],
        body.to_string(),
    )
        .into_response()
}

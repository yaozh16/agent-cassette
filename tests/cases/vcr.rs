//! VCR 透明 MITM：Host 劫持 → 录制转发抄录 / 杀上游后离线回放 / miss 报错；
//! origin 失败（不可达/超时）合成固定体条目落带，回放按录制顺序逐字节复现失败。
//!
//! 全链路真实组件：真实网关进程 + 真实本地 HTTP 上游（裸 TcpListener），
//! 无任何 Mock；离线性（杀上游后回放仍成功）是 VCR 的核心价值断言。

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use agent_cassette::vcr::{VcrConfig, VcrMode, VcrUpstreamConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::common::*;

const EXTERNAL_HOST: &str = "api.external.test";
const SESSION: &str = "vcr-e2e";
const UPSTREAM_BODY: &str = r#"{"up":"ok","v":1}"#;

/// 真实本地 HTTP 上游：读完整请求（含 body），固定 JSON 应答，计数入 hits。
struct Upstream {
    handle: tokio::task::AbortHandle,
}

impl Upstream {
    /// 杀上游（模拟外部服务宕机）：任务即刻终止。
    fn kill(&self) {
        self.handle.abort();
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn start_external_upstream(port: u16, hits: Arc<AtomicUsize>) -> Upstream {
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            // 逐字节读到头部结束，再按 Content-Length 补读 body（裸解析，够用即可）
            let mut buf = Vec::new();
            let mut byte = [0u8; 1];
            loop {
                match socket.read(&mut byte).await {
                    Ok(1) => {
                        buf.push(byte[0]);
                        if buf.ends_with(b"\r\n\r\n") {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let head = String::from_utf8_lossy(&buf).to_string();
            if let Some(len) = content_length(&head) {
                let mut remaining = len;
                let mut scratch = [0u8; 4096];
                while remaining > 0 {
                    let n = remaining.min(scratch.len());
                    let Ok(k) = socket.read(&mut scratch[..n]).await else {
                        break;
                    };
                    if k == 0 {
                        break;
                    }
                    remaining -= k;
                }
            }
            hits.fetch_add(1, Ordering::SeqCst);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                UPSTREAM_BODY.len(),
                UPSTREAM_BODY
            );
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    Upstream {
        handle: task.abort_handle(),
    }
}

fn content_length(head: &str) -> Option<usize> {
    for line in head.split("\r\n") {
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            return value.trim().parse().ok();
        }
    }
    None
}

fn vcr_config(root: &std::path::Path, upstream_port: u16) -> VcrConfig {
    let mut upstreams = HashMap::new();
    upstreams.insert(
        EXTERNAL_HOST.to_string(),
        VcrUpstreamConfig {
            origin: format!("http://127.0.0.1:{upstream_port}"),
            drop_request_headers: vec!["authorization".to_string()],
        },
    );
    VcrConfig {
        root: root.to_string_lossy().to_string(),
        mode: VcrMode::Record,
        session: SESSION.to_string(),
        upstreams,
        ..VcrConfig::default()
    }
}

fn external_request(
    client: &reqwest::Client,
    gateway: &str,
    path: &str,
) -> reqwest::RequestBuilder {
    // 透明 MITM 形态：URL 指向网关，Host 头保留外部域名
    client
        .post(format!("{gateway}{path}"))
        .header("host", EXTERNAL_HOST)
        .header("authorization", "secret-token")
        .json(&serde_json::json!({"q": "vcr"}))
}

#[tokio::test]
async fn vcr_records_then_replays_offline_and_misses() {
    let work = temp_dir("vcr-e2e");
    let upstream_port = free_port();
    let gateway_port = free_port();
    let hits = Arc::new(AtomicUsize::new(0));
    let upstream = start_external_upstream(upstream_port, hits.clone()).await;

    let base = start_gateway_with_vcr(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        gateway_port,
        // 样本磁带供阶段4：未注册 Host 的 LLM 流量走正常 replay 路由而非 miss 502
        vec![sample_script()],
        vcr_config(&work.join("vcr"), upstream_port),
    )
    .await;
    let client = reqwest::Client::new();

    // ---- 阶段1：record —— 转发到真实上游并抄录 ----
    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let recorded: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(recorded["up"], "ok", "record 应返回上游原文");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "record 必须真实转发");

    // ---- 阶段2：切 replay 策略，杀上游，离线回放 ----
    client
        .put(format!("{base}/internal/vcr/policy"))
        .json(&serde_json::json!({"mode": "replay", "session": SESSION}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let policy: serde_json::Value = client
        .get(format!("{base}/internal/vcr/policy"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(policy["mode"], "replay", "策略切换应生效");

    upstream.kill();

    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "上游已杀，回放仍应合成 200");
    let replayed: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(replayed, recorded, "回放 body 应与录制一致");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "回放不得触达上游（离线性核心断言）"
    );

    // ---- 阶段3：miss —— on_miss=error ----
    let resp = external_request(&client, &base, "/v1/other")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502, "指纹未命中应 502 报错而非静默分叉");

    // ---- 未注册 Host 的 LLM 流量不受 VCR 影响 ----
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&group_chat_body())
        .send()
        .await
        .unwrap();
    assert_ne!(resp.status(), 502, "非注册 Host 流量不应进 VCR");
}

const UNREACHABLE_BODY: &str = r#"{"error":{"message":"vcr upstream unreachable","source":"vcr"}}"#;
const TIMEOUT_BODY: &str = r#"{"error":{"message":"vcr upstream timeout","source":"vcr"}}"#;

/// 接受连接后持有不响应的挂起上游：模拟慢 origin 触发网关侧超时。
async fn start_hanging_upstream(port: u16, accepts: Arc<AtomicUsize>) -> Upstream {
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let task = tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            accepts.fetch_add(1, Ordering::SeqCst);
            held.push(socket);
        }
    });
    Upstream {
        handle: task.abort_handle(),
    }
}

fn vcr_config_with_timeout(
    root: &std::path::Path,
    upstream_port: u16,
    origin_timeout_ms: u64,
) -> VcrConfig {
    let mut upstreams = HashMap::new();
    upstreams.insert(
        EXTERNAL_HOST.to_string(),
        VcrUpstreamConfig {
            origin: format!("http://127.0.0.1:{upstream_port}"),
            drop_request_headers: vec!["authorization".to_string()],
        },
    );
    VcrConfig {
        root: root.to_string_lossy().to_string(),
        mode: VcrMode::Record,
        session: SESSION.to_string(),
        origin_timeout_ms,
        upstreams,
        ..VcrConfig::default()
    }
}

async fn switch_replay(client: &reqwest::Client, base: &str) {
    client
        .put(format!("{base}/internal/vcr/policy"))
        .json(&serde_json::json!({"mode": "replay", "session": SESSION}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
}

/// origin 不可达：录制合成 502 固定体条目；起活上游后回放仍逐字节复现 502
/// （若回放触达 live 上游会拿到 200，此处反向证明失败确实从条目复现）。
#[tokio::test]
async fn vcr_records_origin_unreachable_as_synthetic_entry() {
    let work = temp_dir("vcr-unreachable");
    let dead_port = free_port();
    let gateway_port = free_port();
    let base = start_gateway_with_vcr(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        gateway_port,
        vec![],
        vcr_config_with_timeout(&work.join("vcr"), dead_port, 15_000),
    )
    .await;
    let client = reqwest::Client::new();

    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502, "origin 不可达应合成 502");
    assert_eq!(resp.text().await.unwrap(), UNREACHABLE_BODY);

    let hits = Arc::new(AtomicUsize::new(0));
    let _upstream = start_external_upstream(dead_port, hits.clone()).await;
    switch_replay(&client, &base).await;

    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502, "live 上游已起，回放仍应复现录制期 502");
    assert_eq!(resp.text().await.unwrap(), UNREACHABLE_BODY);
    assert_eq!(hits.load(Ordering::SeqCst), 0, "回放不得触达上游");
}

/// origin 超时：录制合成 504 固定体条目；离线回放逐字节复现。
#[tokio::test]
async fn vcr_records_origin_timeout_as_synthetic_entry() {
    let work = temp_dir("vcr-timeout");
    let upstream_port = free_port();
    let gateway_port = free_port();
    let accepts = Arc::new(AtomicUsize::new(0));
    let _upstream = start_hanging_upstream(upstream_port, accepts.clone()).await;

    let base = start_gateway_with_vcr(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        gateway_port,
        vec![],
        vcr_config_with_timeout(&work.join("vcr"), upstream_port, 300),
    )
    .await;
    let client = reqwest::Client::new();

    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 504, "origin 挂起应触发网关超时合成 504");
    assert_eq!(resp.text().await.unwrap(), TIMEOUT_BODY);
    assert_eq!(accepts.load(Ordering::SeqCst), 1, "录制应真实连接过 origin");

    switch_replay(&client, &base).await;

    let replay_started = std::time::Instant::now();
    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 504, "回放应复现录制期 504");
    assert_eq!(resp.text().await.unwrap(), TIMEOUT_BODY);
    let replay_elapsed = replay_started.elapsed();
    assert!(
        replay_elapsed >= std::time::Duration::from_millis(300),
        "回放须复现录制时延: 合成 504 录制耗时 300ms, 实际回放 {replay_elapsed:?}"
    );
    assert!(
        replay_elapsed < std::time::Duration::from_secs(5),
        "时延复现不应显著超过录制值: {replay_elapsed:?}"
    );
    assert_eq!(
        accepts.load(Ordering::SeqCst),
        1,
        "回放不得再连 origin（离线性）"
    );
}

/// 同 URL 失败→重试成功的录制序列：回放按录制顺序先 502 后 200，
/// 消费越界后饱和取末条（旧 last 语义的兜底行为保持不变）。
#[tokio::test]
async fn vcr_replays_same_url_entries_in_recorded_order() {
    let work = temp_dir("vcr-order");
    let upstream_port = free_port();
    let gateway_port = free_port();
    let base = start_gateway_with_vcr(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        gateway_port,
        vec![],
        vcr_config_with_timeout(&work.join("vcr"), upstream_port, 15_000),
    )
    .await;
    let client = reqwest::Client::new();

    // 录制第 1 次：origin 未起 → 502 合成条目
    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);

    // 录制第 2 次：起 origin → 200 真实条目（同指纹桶两条）
    let hits = Arc::new(AtomicUsize::new(0));
    let _upstream = start_external_upstream(upstream_port, hits.clone()).await;
    let resp = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    switch_replay(&client, &base).await;

    let first = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(first.status(), 502, "回放第 1 次应复现录制期失败");
    assert_eq!(first.text().await.unwrap(), UNREACHABLE_BODY);

    let second = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(second.status(), 200, "回放第 2 次应复现录制期成功");
    assert_eq!(
        second.json::<serde_json::Value>().await.unwrap()["up"],
        "ok"
    );

    let third = external_request(&client, &base, "/v1/data?x=1")
        .send()
        .await
        .unwrap();
    assert_eq!(third.status(), 200, "消费越界后饱和取末条（last 语义兜底）");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "回放全程零上游触达");
}

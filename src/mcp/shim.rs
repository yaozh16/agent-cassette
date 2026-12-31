//! `agent-cassette mcp` shim 运行时：agent 与 MCP server 之间的 stdio 桥。
//!
//! record：真实 MCP server 作为子进程直通（逐行转发），帧异步上报网关；
//! replay：无子进程，每个请求经网关内容寻址匹配，按录制时延写回。

use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::common::contracts::mcp::{McpFrame, McpFrameBatch, McpReplayRequest};
use crate::common::helpers::error::{Error, Result};

const REPORT_RETRIES: usize = 3;

pub async fn run_record_shim(
    session_id: String,
    api_url: String,
    server_cmd: Vec<String>,
) -> Result<()> {
    if server_cmd.is_empty() {
        return Err(Error::Invalid(
            "record mode requires a server command after --".into(),
        ));
    }
    let mut child = tokio::process::Command::new(&server_cmd[0])
        .args(&server_cmd[1..])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .map_err(|e| Error::Invalid(format!("spawn MCP server {:?}: {e}", server_cmd[0])))?;
    let mut child_stdin = child.stdin.take().expect("child stdin");
    let child_stdout = child.stdout.take().expect("child stdout");

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<McpFrame>();
    let reporter = tokio::spawn(report_frames(api_url, session_id, rx));

    let tx_in = tx.clone();
    let pump_in = tokio::spawn(async move {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let observed_at_us = now_us();
            let _ = tx_in.send(McpFrame {
                direction: crate::common::contracts::mcp::FrameDirection::C2s,
                line: line.clone(),
                observed_at_us,
            });
            if child_stdin.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if child_stdin.write_all(b"\n").await.is_err() {
                break;
            }
        }
        let _ = child_stdin.shutdown().await;
    });

    let pump_out = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        let mut lines = BufReader::new(child_stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let observed_at_us = now_us();
            let _ = tx.send(McpFrame {
                direction: crate::common::contracts::mcp::FrameDirection::S2c,
                line: line.clone(),
                observed_at_us,
            });
            if stdout.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if stdout.write_all(b"\n").await.is_err() {
                break;
            }
        }
        let _ = stdout.shutdown().await;
    });

    let status = child.wait().await?;
    let _ = pump_in.await;
    let _ = pump_out.await;
    // 发送端随泵任务结束自然关闭；reporter 排空后退出。
    let _ = reporter.await;
    if let Some(code) = status.code() {
        std::process::exit(code);
    }
    Ok(())
}

pub async fn run_replay_shim(session_id: String, api_url: String) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .unwrap_or_default();
    let url = format!(
        "{}/internal/mcp/sessions/{}/call",
        api_url.trim_end_matches('/'),
        session_id
    );
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let send = client
            .post(&url)
            .json(&McpReplayRequest {
                request_raw: line.clone(),
            })
            .send()
            .await;
        let decoded = match send {
            Ok(resp) if resp.status().is_success() => resp
                .json::<crate::common::contracts::mcp::McpReplayResponse>()
                .await
                .map_err(|e| Error::Internal(format!("mcp gateway decode: {e}"))),
            Ok(resp) => Err(Error::Internal(format!(
                "mcp gateway call: status {}",
                resp.status()
            ))),
            Err(e) => Err(Error::Internal(format!("mcp gateway call: {e}"))),
        };
        let replay = match decoded {
            Ok(replay) => replay,
            Err(e) => {
                eprintln!("agent-cassette mcp: {e}");
                continue;
            }
        };
        if replay.delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(replay.delay_ms)).await;
        }
        let patched = rewrite_id(&replay.response_raw, &line);
        stdout.write_all(patched.as_bytes()).await?;
        stdout.write_all(b"\n").await?;
        stdout.flush().await?;
    }
    Ok(())
}

/// 逐帧有序上报（失败重试后丢弃并告警，不阻断直通）。
async fn report_frames(
    api_url: String,
    session_id: String,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<McpFrame>,
) {
    let client = reqwest::Client::new();
    let url = format!(
        "{}/internal/mcp/sessions/{}/frames",
        api_url.trim_end_matches('/'),
        session_id
    );
    while let Some(frame) = rx.recv().await {
        let batch = McpFrameBatch {
            frames: vec![frame],
        };
        let mut delivered = false;
        for _ in 0..REPORT_RETRIES {
            if let Ok(resp) = client.post(&url).json(&batch).send().await {
                if resp.status().is_success() {
                    delivered = true;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if !delivered {
            eprintln!("agent-cassette mcp: frame report dropped (gateway unreachable)");
        }
    }
}

/// 回放响应的 id 改写：录制时的 id 与回放时请求的 id 可能不同。
fn rewrite_id(response_raw: &str, request_raw: &str) -> String {
    let mut response: serde_json::Value = match serde_json::from_str(response_raw) {
        Ok(value) => value,
        Err(_) => return response_raw.to_string(),
    };
    let request_id = serde_json::from_str::<serde_json::Value>(request_raw)
        .ok()
        .and_then(|req| req.get("id").cloned());
    if let Some(id) = request_id {
        if let Some(object) = response.as_object_mut() {
            object.insert("id".to_string(), id);
        }
    }
    serde_json::to_string(&response).unwrap_or_else(|_| response_raw.to_string())
}

fn now_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

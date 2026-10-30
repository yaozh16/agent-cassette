//! MCP 网关 e2e：真实 stdio JSON-RPC echo server（bash 实现，与参考桥同款
//! 最小 MCP 生命周期）+ 真实 shim 子进程（CARGO_BIN_EXE_agent-cassette）+
//! 真实网关 HTTP 端点。录制直通观测 → 磁带；回放内容寻址 + FIFO + 时延。

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::common::{free_port, start_gateway_with_mcp, temp_dir};

/// 最小真实 MCP stdio server：initialize / tools/list / tools/call / ping。
/// tools/call 的结果回显参数（带 b/a 键序差异容忍校验用的确定性输出）。
const ECHO_SERVER: &str = r#"#!/bin/bash
while IFS= read -r line; do
  id=$(printf '%s' "$line" | grep -o '"id":[0-9]*' | head -1 | cut -d: -f2)
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"echo","version":"1.0"}}}\n' "$id" ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"echo","description":"echo tool","inputSchema":{"type":"object"}}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      args=$(printf '%s' "$line" | grep -o '"arguments":{[^}]*}' | head -1 | cut -d: -f2-)
      clean=$(printf '%s' "$args" | tr -d '"{}')
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"echo:%s"}],"isError":false}}\n' "$id" "$clean" ;;
    *'"method":"ping"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
  esac
done
"#;

fn write_echo_server(work: &std::path::Path) -> std::path::PathBuf {
    let path = work.join("echo-mcp.sh");
    std::fs::write(&path, ECHO_SERVER).unwrap();
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    std::fs::set_permissions(&path, perms).unwrap();
    path
}

struct ShimProcess {
    child: std::process::Child,
    reader: BufReader<std::process::ChildStdout>,
}

impl ShimProcess {
    fn spawn(args: &[&str]) -> Self {
        let binary = env!("CARGO_BIN_EXE_agent-cassette");
        let mut child = Command::new(binary)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn mcp shim");
        let stdout = child.stdout.take().expect("shim stdout");
        Self {
            child,
            reader: BufReader::new(stdout),
        }
    }

    fn send(&mut self, line: &str) {
        let stdin = self.child.stdin.as_mut().expect("shim stdin");
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    fn recv(&mut self) -> String {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("read shim line");
        line.trim().to_string()
    }

    fn finish(mut self) -> std::process::ExitStatus {
        drop(self.child.stdin.take());
        self.child.wait().expect("wait shim")
    }
}

fn req(id: u64, method: &str, params: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}")
}

fn tool_call(id: u64, args: &str) -> String {
    req(
        id,
        "tools/call",
        &format!("{{\"name\":\"echo\",\"arguments\":{args}}}"),
    )
}

/// 录制：shim 直通真实 echo server，帧上报网关配对落带；
/// agent 侧拿到真实响应，磁带含微秒时刻与时长。
#[tokio::test]
async fn record_shim_observes_and_pairs_calls() {
    let work = temp_dir("mcp-record");
    let mcp_root = work.join("mcp");
    let echo = write_echo_server(&work);
    let base = start_gateway_with_mcp(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        &mcp_root,
    )
    .await;
    let echo_str = echo.to_string_lossy().to_string();
    let session = "mcp-e2e-record".to_string();
    let base_url = base.clone();

    let handle = tokio::task::spawn_blocking(move || {
        let mut shim = ShimProcess::spawn(&[
            "mcp",
            "--mode",
            "record",
            "--session",
            &session,
            "--api",
            &base_url,
            "--",
            "bash",
            &echo_str,
        ]);
        shim.send(&req(1, "initialize", "{}"));
        let init_resp = shim.recv();
        shim.send("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}");
        shim.send(&req(2, "tools/list", "{}"));
        let list_resp = shim.recv();
        shim.send(&tool_call(3, r#"{"msg":"hello"}"#));
        let call_resp = shim.recv();
        shim.send(&tool_call(4, r#"{"msg":"hello"}"#));
        let call_resp2 = shim.recv();
        let status = shim.finish();
        (init_resp, list_resp, call_resp, call_resp2, status)
    });
    let (init_resp, list_resp, call_resp, call_resp2, status) = handle.await.unwrap();
    assert!(status.success(), "shim exit: {status}");
    // 直通：agent 收到的是真实 echo server 响应。
    assert!(
        init_resp.contains("\"serverInfo\":{\"name\":\"echo\""),
        "{init_resp}"
    );
    assert!(list_resp.contains("\"name\":\"echo\""), "{list_resp}");
    assert!(call_resp.contains("echo:msg:hello"), "{call_resp}");
    // 同参两次调用：响应内容一致（id 各自对应请求，直通不改写）。
    assert!(
        call_resp2.contains("echo:msg:hello") && call_resp2.contains("\"id\":4"),
        "{call_resp2}"
    );

    // 上报异步完成（shim 退出前 reporter 已排空），短暂轮询兜底。
    let client = reqwest::Client::new();
    let mut calls = Vec::new();
    for _ in 0..20 {
        if let Ok(value) = client
            .get(format!("{base}/internal/mcp/sessions/mcp-e2e-record"))
            .send()
            .await
        {
            if value.status().is_success() {
                calls = value.json::<serde_json::Value>().await.unwrap()["calls"]
                    .as_array()
                    .unwrap()
                    .clone();
                if calls.len() >= 4 {
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(calls.len(), 4, "paired calls: {calls:?}");
    assert_eq!(calls[0]["method"], "initialize");
    assert_eq!(calls[1]["method"], "tools/list");
    assert_eq!(calls[2]["method"], "tools/call");
    assert_eq!(calls[2]["tool_call"]["tool_name"], "echo");
    assert_eq!(
        calls[2]["tool_call"]["canonical_args"],
        serde_json::json!({"msg":"hello"}).to_string()
    );
    assert!(calls[2]["started_at_us"].as_u64().unwrap() > 0);
    let file_calls =
        std::fs::read_to_string(mcp_root.join("mcp-e2e-record/v1.calls.jsonl")).unwrap();
    assert_eq!(
        file_calls.lines().filter(|l| !l.trim().is_empty()).count(),
        4
    );
}

/// 回放：内容寻址匹配（含参数键序差异）、同参 FIFO 消费、id 改写、
/// miss 合成 error。
#[tokio::test]
async fn replay_shim_matches_content_addressed_calls() {
    let work = temp_dir("mcp-replay");
    let mcp_root = work.join("mcp");
    // 用录制路径先造带（复用 echo server）。
    let echo = write_echo_server(&work);
    let base = start_gateway_with_mcp(
        &work.join("scripts"),
        &work.join("telemetry.ndjson"),
        free_port(),
        &mcp_root,
    )
    .await;
    let echo_str = echo.to_string_lossy().to_string();
    let base_url = base.clone();
    let record_session = "mcp-e2e-replay".to_string();
    let handle = tokio::task::spawn_blocking(move || {
        let mut shim = ShimProcess::spawn(&[
            "mcp",
            "--mode",
            "record",
            "--session",
            &record_session,
            "--api",
            &base_url,
            "--",
            "bash",
            &echo_str,
        ]);
        shim.send(&req(1, "initialize", "{}"));
        let _ = shim.recv();
        shim.send(&req(2, "tools/list", "{}"));
        let _ = shim.recv();
        shim.send(&tool_call(3, r#"{"b":1,"a":2}"#));
        let first = shim.recv();
        shim.send(&tool_call(4, r#"{"b":1,"a":2}"#));
        let second = shim.recv();
        let status = shim.finish();
        (first, second, status)
    });
    let (first, second, status) = handle.await.unwrap();
    assert!(status.success());
    // 录制侧两次同参调用结果相同；回放需按 FIFO 区分（这里验证可回放）。
    assert!(first.contains("echo:") && second.contains("echo:"));

    let base_url = base.clone();
    let handle = tokio::task::spawn_blocking(move || {
        let mut shim = ShimProcess::spawn(&[
            "mcp",
            "--mode",
            "replay",
            "--session",
            "mcp-e2e-replay",
            "--api",
            &base_url,
        ]);
        shim.send(&req(10, "initialize", "{}"));
        let init = shim.recv();
        shim.send(&req(11, "tools/list", "{}"));
        let list = shim.recv();
        // 参数键序与录制不同（{"a":2,"b":1} vs {"b":1,"a":2}）：canonical 匹配命中。
        shim.send(&tool_call(12, r#"{"a":2,"b":1}"#));
        let call = shim.recv();
        // 同参第二次：FIFO 消费第二条录制。
        shim.send(&tool_call(13, r#"{"a":2,"b":1}"#));
        let call2 = shim.recv();
        // 未知参数：miss → JSON-RPC error。
        shim.send(&tool_call(14, r#"{"a":2,"b":1,"c":3}"#));
        let miss = shim.recv();
        let status = shim.finish();
        (init, list, call, call2, miss, status)
    });
    let (init, list, call, call2, miss, status) = handle.await.unwrap();
    assert!(status.success(), "shim exit: {status}");
    // id 改写：回放响应携带回放时请求的 id（10/11/12…），而非录制时 id。
    assert!(init.contains("\"id\":10"), "{init}");
    assert!(init.contains("\"serverInfo\":{\"name\":\"echo\""));
    assert!(list.contains("\"id\":11"), "{list}");
    assert!(
        call.contains("\"id\":12") && call.contains("echo:"),
        "{call}"
    );
    assert!(
        call2.contains("\"id\":13") && call2.contains("echo:"),
        "{call2}"
    );
    assert!(
        miss.contains("\"id\":14") && miss.contains("-32003") && miss.contains("mcp tape miss"),
        "{miss}"
    );
}

//! 真实 Provider SSE 回归：真实二进制、真实端口、真实 MaaS，禁止 Mock。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

#[path = "common/provider.rs"]
mod provider;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_agent-cassette")
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agent-cassette-provider-sse-e2e-{}",
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).expect("create e2e work directory");
    dir
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind random port");
    listener.local_addr().expect("read random port").port()
}

fn write_config(
    work: &Path,
    port: u16,
    provider: &agent_cassette::proxy::provider::ProviderConfig,
) -> PathBuf {
    let mut config: toml::Value =
        toml::from_str(&agent_cassette::config::render_default_toml(false))
            .expect("parse generated config");
    config["gateway"]["transport"]["listen_addr"] =
        toml::Value::String(format!("127.0.0.1:{port}"));
    config["proxy"]["provider"] = toml::Value::try_from(provider).expect("serialize Provider");
    config["operation_directory"]["root"] = toml::Value::String(work.display().to_string());
    config["script_store"]["root"] =
        toml::Value::String(work.join("scripts").display().to_string());
    config["control"]["state"]["state_file"] =
        toml::Value::String(work.join("control-state.json").display().to_string());
    config["telemetry"]["export_path"] =
        toml::Value::String(work.join("telemetry.ndjson").display().to_string());

    let path = work.join("config.toml");
    std::fs::write(
        &path,
        toml::to_string_pretty(&config).expect("serialize e2e config"),
    )
    .expect("write e2e config");
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(bin()).args(args).output().expect("run binary")
}

struct DaemonGuard {
    pid_file: PathBuf,
}

impl Drop for DaemonGuard {
    fn drop(&mut self) {
        let _ = run(&["stop", "--pid-file", self.pid_file.to_str().unwrap()]);
    }
}

async fn wait_ready(base: &str, log_file: &Path) {
    let client = reqwest::Client::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if client.get(format!("{base}/healthz")).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = std::fs::read_to_string(log_file).unwrap_or_default();
    panic!("gateway did not become ready at {base}: {log}");
}

fn assert_complete_sse(label: &str, body: &str) {
    let mut content = String::new();
    let mut done = false;
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            done = true;
            continue;
        }
        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(data) else {
            continue;
        };
        if let Some(delta) = chunk["choices"][0]["delta"]["content"].as_str() {
            content.push_str(delta);
        }
    }
    assert!(done, "{label} response must contain [DONE]: {body}");
    assert!(
        !content.trim().is_empty(),
        "{label} response must contain non-empty content: {body}"
    );
}

async fn post_sse(client: &reqwest::Client, url: &str, request: &serde_json::Value) -> String {
    let response = client
        .post(url)
        .json(request)
        .send()
        .await
        .expect("send gateway request");
    let status = response.status();
    let body = response.text().await.expect("read SSE response");
    assert!(status.is_success(), "gateway returned {status}: {body}");
    body
}

#[tokio::test]
async fn repeated_record_preserves_complete_real_provider_sse() {
    let work = temp_dir();
    let port = free_port();
    let provider = provider::live_provider();
    let config = write_config(&work, port, &provider);
    let pid_file = work.join("agent-cassette.pid");
    let log_file = work.join("agent-cassette.log");
    let output = run(&[
        "start",
        "--daemon",
        "--config",
        config.to_str().unwrap(),
        "--pid-file",
        pid_file.to_str().unwrap(),
        "--log-file",
        log_file.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "daemon start failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let _guard = DaemonGuard { pid_file };

    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base, &log_file).await;
    let client = reqwest::Client::new();
    let request = serde_json::json!({
        "model": provider.model,
        "messages": [{
            "role": "user",
            "content": "用一句话介绍你自己"
        }],
        "stream": true
    });
    let record_url =
        format!("{base}/mode/record/sessions/provider-sse-regression/v1/chat/completions");

    let first = post_sse(&client, &record_url, &request).await;
    assert_complete_sse("first record", &first);
    let second = post_sse(&client, &record_url, &request).await;
    assert_complete_sse("second record", &second);

    let replay = post_sse(
        &client,
        &format!("{base}/mode/replay/v1/chat/completions"),
        &request,
    )
    .await;
    assert_complete_sse("direct replay after repeated record", &replay);
}

//! Web BFF 剧本条件编辑真实回归：真实核心服务、真实 Web 进程与真实端口。

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use agent_cassette::bootstrap::ServerBootstrap;
use agent_cassette::common::operation_directory::{
    create_operation_directory, OperationDirectoryConfig,
};
use agent_cassette::config::AppConfig;

fn web_bin() -> &'static str {
    env!("CARGO_BIN_EXE_agent-cassette-web")
}

fn temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "agent-cassette-web-script-edit-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

async fn wait_ready(url: &str) {
    let client = reqwest::Client::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if client.get(url).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("service did not become ready: {url}");
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn config(root: &std::path::Path, port: u16) -> AppConfig {
    AppConfig::from_toml_str(&format!(
        r#"
[operation_directory]
root = "{}"
[gateway]
[gateway.auth]
enabled = false
[gateway.router]
default_mode = "replay"
[gateway.transport]
listen_addr = "127.0.0.1:{port}"
[proxy]
[proxy.forward]
recording = false
[proxy.governance]
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://127.0.0.1:9/v1"
api_key_env = "UNUSED"
[recorder]
[recorder.format]
provider = "openai"
[recorder.hook]
[recorder.hook.execution]
[recorder.hook.execution.cli]
[recorder.hook.store]
[recorder.trim]
[replay]
[replay.fallback]
[replay.fault]
[replay.hook]
[replay.hook.execution]
[replay.hook.execution.cli]
[replay.matcher]
select = "latest"
[replay.probe]
[replay.shaping]
mode = "direct"
[replay.shaping.direct]
ttft_ms = 1
tpot_ms = 1
[replay.shaping.model]
[replay.shaping.model.base]
[replay.shaping.model.kv]
[replay.shaping.model.pd]
[replay.shaping.model.prefix]
[replay.shaping.model.queue]
[script_store]
root = "data/scripts"
[control]
[control.runtime]
[control.script]
[control.account]
[control.state]
state_file = "data/control-state.json"
[telemetry]
export_path = "data/telemetry.ndjson"
"#,
        root.display()
    ))
    .unwrap()
}

#[tokio::test]
async fn web_proxy_preserves_etag_for_conditional_script_edit() {
    let work = temp_dir();
    let runtime_dir = work.join("runtime");
    std::fs::create_dir_all(&runtime_dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
    let core_port = free_port();
    let web_port = free_port();
    std::fs::create_dir_all(work.join("data")).unwrap();
    std::fs::write(work.join("data/upstreams.json"), r#"{"entries":[]}"#).unwrap();
    let cfg = config(&work, core_port);
    let directory =
        create_operation_directory(&OperationDirectoryConfig { root: work.clone() }).unwrap();
    let core_task =
        tokio::spawn(async move { ServerBootstrap::new(&cfg, directory).serve(None).await });
    let core_base = format!("http://127.0.0.1:{core_port}");
    wait_ready(&format!("{core_base}/healthz")).await;

    let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist");
    let web = Command::new(web_bin())
        .args([
            "--listen",
            &format!("127.0.0.1:{web_port}"),
            "--dist",
            dist.to_str().unwrap(),
        ])
        .spawn()
        .unwrap();
    let _web_guard = ChildGuard(web);
    let web_base = format!("http://127.0.0.1:{web_port}");
    wait_ready(&format!("{web_base}/healthz")).await;

    let client = reqwest::Client::new();
    let script = serde_json::json!({
        "meta": {
            "id": "web-etag", "name": "web etag", "version": 1,
            "created_at_us": 100, "node_count": 1,
            "provider": "dashscope", "model": "GLM-5.2", "tags": []
        },
        "nodes": [{
            "match_key": {"type": "prefix", "value": "web-etag"},
            "response": {
                "chunks": [{"delta": "ok", "ts_ms": 0, "tool_calls": []}],
                "ttft_ms": 1, "tpot_ms": 1, "finish_reason": "stop"
            },
            "weight": 1.0
        }],
        "request_raw": {
            "model": "GLM-5.2",
            "messages": [{"role": "user", "content": "web-etag"}],
            "stream": true
        }
    });
    let imported = client
        .post(format!("{core_base}/internal/scripts"))
        .json(&script)
        .send()
        .await
        .unwrap();
    assert_eq!(imported.status(), reqwest::StatusCode::CREATED);

    let detail = client
        .get(format!("{web_base}/api/internal/scripts/web-etag"))
        .send()
        .await
        .unwrap();
    assert_eq!(detail.status(), reqwest::StatusCode::OK);
    let first_etag = detail
        .headers()
        .get(reqwest::header::ETAG)
        .expect("Web BFF must preserve core ETag")
        .to_str()
        .unwrap()
        .to_string();
    let unchanged: serde_json::Value = detail.json().await.unwrap();

    let saved = client
        .put(format!("{web_base}/api/internal/scripts/web-etag"))
        .header(reqwest::header::IF_MATCH, &first_etag)
        .json(&unchanged)
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), reqwest::StatusCode::NO_CONTENT);
    let second_etag = saved
        .headers()
        .get(reqwest::header::ETAG)
        .expect("Web BFF must preserve updated ETag")
        .to_str()
        .unwrap()
        .to_string();
    assert_ne!(first_etag, second_etag);

    let stale = client
        .put(format!("{web_base}/api/internal/scripts/web-etag"))
        .header(reqwest::header::IF_MATCH, first_etag)
        .json(&unchanged)
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status(), reqwest::StatusCode::PRECONDITION_FAILED);

    core_task.abort();
}

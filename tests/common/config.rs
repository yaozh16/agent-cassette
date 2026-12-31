//! End-to-end gateway configuration and per-test directories.
use agent_cassette::{
    gateway::GatewayConfig, proxy::ProxyConfig, recorder::RecorderConfig, replay::ReplayConfig,
    script_store::ScriptStoreConfig, telemetry::TelemetryConfig,
};
#[derive(serde::Deserialize)]
pub struct TestConfig {
    pub gateway: GatewayConfig,
    pub proxy: ProxyConfig,
    pub recorder: RecorderConfig,
    pub replay: ReplayConfig,
    pub script_store: ScriptStoreConfig,
    pub telemetry: TelemetryConfig,
}

pub fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("agent-cassette-e2e-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

pub fn base_toml(
    port: u16,
    script_root: &str,
    telemetry_path: &str,
    shaping_mode: &str,
    state_file: &str,
) -> String {
    format!(
        r#"
[gateway.transport]
listen_addr = "127.0.0.1:{port}"
[gateway.protocol]
[gateway.router]
default_mode = "replay"
[gateway.auth]
enabled = false
[gateway.control]
[gateway.telemetry]

[proxy.forward]
recording = false
[proxy.governance]
[proxy.account]
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://127.0.0.1:9/v1"
api_key_env = "UNUSED"
[proxy.trajectory]
[proxy.telemetry]

[recorder.session]
[recorder.builder]
[recorder.trim]
[recorder.format]
provider = "openai"
[recorder.version]
[recorder.telemetry]

[replay]
seed = 42
[replay.shaping]
mode = "{shaping_mode}"
[replay.shaping.direct]
ttft_ms = 5
tpot_ms = 5
[replay.shaping.model.base]
ttft_ms = 5
tpot_ms = 5
[replay.shaping.model.queue]
limit = 100
[replay.shaping.model.kv]
cache_hit_rate = 0.5
[replay.shaping.model.prefix]
tokens_per_ms = 100.0
[replay.shaping.model.pd]
separated = false
[replay.fault]
enabled = false

[script_store]
root = "{script_root}"
[control.runtime]
[control.script]
[control.account]
[control.state]
state_file = "{state_file}"
[telemetry]
export_path = "{telemetry_path}"
buffer_capacity = 64
"#
    )
}

pub fn parse_config(raw: &str) -> TestConfig {
    toml::from_str(raw).expect("parse test config")
}

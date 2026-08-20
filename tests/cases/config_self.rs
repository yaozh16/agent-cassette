//! 配置自管理：schema 生成产物解析/校验、JSON 往返、未知字段拒绝。

use agent_cassette::common::config::Config;
use agent_cassette::config::AppConfig;

use crate::common::*;

fn example_text() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config.example.toml");
    std::fs::read_to_string(&path).expect("config.example.toml must exist")
}

#[test]
fn generated_example_parses_and_validates() {
    let cfg =
        AppConfig::from_toml_str(&example_text()).expect("example config must parse+validate");
    assert!(!cfg.gateway.transport.listen_addr.is_empty());
    assert!(!cfg.telemetry.export_path.as_os_str().is_empty());
}

#[test]
fn default_template_from_schema_parses_and_validates() {
    let toml = agent_cassette::config::render_default_toml(true);
    let cfg = AppConfig::from_toml_str(&toml).expect("schema 默认模板应可解析+校验");
    assert!(!cfg.gateway.transport.listen_addr.is_empty());
    assert!(!cfg.proxy.provider.api_base.is_empty());
}

#[test]
fn config_json_roundtrip_preserves_shape() {
    let cfg = AppConfig::from_toml_str(&example_text()).unwrap();
    let json = cfg.to_json();
    let back = AppConfig::from_json(json.clone()).expect("json roundtrip must parse+validate");
    assert_eq!(back.to_json(), json, "to_json → from_json → to_json 应一致");
}

#[test]
fn unknown_field_is_rejected() {
    let work = temp_dir("config-self");
    let scripts = work.join("scripts");
    let telemetry = work.join("telemetry.ndjson");
    let state = work.join("control-state.json");
    let mut toml = base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry.to_str().unwrap(),
        "direct",
        state.to_str().unwrap(),
    );
    toml.push_str("\n[gateway.auth]\nbogus = true\n");
    assert!(
        AppConfig::from_toml_str(&toml).is_err(),
        "deny_unknown_fields 应拒绝未声明字段"
    );
}

#[tokio::test]
async fn schema_api_returns_single_root_schema() {
    let work = temp_dir("config-schema-api");
    let scripts = work.join("scripts");
    let telemetry = work.join("telemetry.ndjson");
    let base = start_gateway(&scripts, &telemetry, free_port(), "direct", vec![]).await;
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{base}/internal/schema"))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let schema: serde_json::Value = resp.json().await.unwrap();
    let defs = schema["$defs"].as_object().expect("root schema 应有 $defs");
    for key in [
        "RuntimePolicy",
        "GovernanceConfig",
        "ServiceGroupConfig",
        "ReplayConfig",
    ] {
        assert!(defs.contains_key(key), "root schema $defs 应含 {key}");
    }
    assert!(
        schema["properties"]["replay"].is_object(),
        "root schema 顶层应含 replay section"
    );
}

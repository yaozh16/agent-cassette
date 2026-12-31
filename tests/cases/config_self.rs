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

#[test]
fn refresh_config_keeps_named_groups_and_upstreams() {
    use std::{fs, process::Command};

    let path = temp_dir("refresh-config").join("config.toml");
    let generate = |options: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_agent-cassette"))
            .arg("gen-config")
            .args(options)
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    generate(&[]);
    let mut config: toml::Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    config["proxy"]["provider"]["model"] = "operator-model".into();
    let groups: toml::Table = toml::from_str(
        "[team-a]\nmode_enable = { replay = true }\n[team-b]\nmode_enable = { record = true }",
    )
    .unwrap();
    config["service_groups"] = toml::Value::Table(groups);
    config["vcr"]["upstreams"] =
        toml::from_str("['api.example.org']\norigin = 'https://upstream.example.org'").unwrap();
    config["vcr"]
        .as_table_mut()
        .unwrap()
        .remove("origin_timeout_ms");
    let input = format!("# old file comment\n{}", toml::to_string(&config).unwrap());
    fs::write(&path, input).unwrap();
    generate(&[]);

    let filled = fs::read_to_string(&path).unwrap();
    assert!(filled.contains("# old file comment"));
    let filled_values: toml::Value = toml::from_str(&filled).unwrap();
    assert!(filled_values["vcr"]["origin_timeout_ms"].is_integer());
    let (before_timeout, _) = filled.split_once("origin_timeout_ms =").unwrap();
    assert!(before_timeout.lines().last().unwrap().starts_with("# "));
    generate(&["--overwrite-comments"]);
    let refreshed = fs::read_to_string(&path).unwrap();
    let loaded = AppConfig::from_toml_str(&refreshed).unwrap();
    assert_eq!(
        loaded.to_json(),
        AppConfig::from_toml_str(&filled).unwrap().to_json()
    );
    assert_eq!(loaded.proxy.provider.model, "operator-model");
    assert_eq!(loaded.service_groups.len(), 2);
    let values = loaded.to_json();
    assert_eq!(
        values["service_groups"]["team-a"]["mode_enable"]["replay"],
        true
    );
    assert_eq!(
        values["service_groups"]["team-a"]["mode_enable"]["record"],
        false
    );
    assert_eq!(
        values["service_groups"]["team-b"]["mode_enable"]["record"],
        true
    );
    assert_eq!(
        loaded.vcr.upstreams["api.example.org"].origin,
        "https://upstream.example.org"
    );
    assert!(!refreshed.contains("# old file comment"));
    assert!(refreshed.lines().any(|line| line.starts_with('#')));
}

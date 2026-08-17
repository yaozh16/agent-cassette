use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::request::NormalizedRequest;
use agent_cassette::control::script::{create_script_control, ScriptControlConfig};
use agent_cassette::recorder::create_recorder;
use agent_cassette::recorder::session::{ChunkRecord, Trajectory};
use agent_cassette::script_store::{create_store, ScriptStore, ScriptStoreConfig};
use agent_cassette::telemetry::start_telemetry;

use crate::common::*;

#[tokio::test]
async fn recorder_produces_versioned_script() {
    let work = temp_dir("recorder");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let cfg = parse_config(&base_toml(
        port,
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));

    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(&cfg.recorder, store.clone(), sink, group_stores).unwrap();

    let traj = Trajectory {
        session_id: "rec-session-1".to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "hello recorded".to_string(),
            has_tools: false,
        },
        request_raw: None,
        chunks: vec![
            ChunkRecord {
                delta: "A".to_string(),
                ts_ms: 10,
                tool_calls: vec![],
            },
            ChunkRecord {
                delta: "B".to_string(),
                ts_ms: 30,
                tool_calls: vec![],
            },
        ],
        ttft_ms: 10,
        tpot_ms: Some(20),
        finish_reason: Some("stop".to_string()),
    };

    let first = recorder.record_trajectory(traj.clone()).await.unwrap();
    assert_eq!(first.meta.version, 1);
    let second = recorder.record_trajectory(traj).await.unwrap();
    assert_eq!(second.meta.version, 2);

    let loaded = store.get_script(&first.meta.id, None).unwrap();
    assert_eq!(loaded.meta.version, 2);
    assert_eq!(loaded.nodes.len(), 1);
    assert_eq!(loaded.nodes[0].response.chunks.len(), 2);
}

#[tokio::test]
async fn script_cross_provider_roundtrip() {
    let work = temp_dir("roundtrip");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let cfg = parse_config(&base_toml(
        free_port(),
        scripts.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));
    let store = create_store(&cfg.script_store).unwrap();
    let control = create_script_control(&ScriptControlConfig {}, store.clone());

    let v1 = control.import_script(sample_script()).unwrap();
    assert_eq!(v1.meta.version, 1);

    let openai_json = control.export_script("s1", "openai").unwrap();
    let anthropic_json = control.export_script("s1", "anthropic").unwrap();
    assert_eq!(anthropic_json["provider"].as_str(), Some("anthropic"));
    assert!(anthropic_json["messages"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert_eq!(openai_json["provider"].as_str(), Some("openai"));

    let v2 = control
        .import_script_json(&anthropic_json, "anthropic")
        .unwrap();
    assert_eq!(v2.meta.version, 2);
    assert_eq!(v2.nodes.len(), 1);
    assert_eq!(v2.nodes[0].response.chunks.len(), 2);

    store.delete_script("s1").unwrap();
    assert!(store.list_meta().unwrap().is_empty());
}

#[tokio::test]
async fn group_recording_syncs_to_global() {
    let work = temp_dir("groupsync");
    let global_root = work.join("global");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let cfg = parse_config(&base_toml(
        port,
        global_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        "direct",
    ));
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let global = create_store(&cfg.script_store).unwrap();
    let group_root = work.join("group");
    let group_store = create_store(&ScriptStoreConfig { root: group_root }).unwrap();
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    group_stores
        .write()
        .unwrap()
        .insert("g1".to_string(), group_store.clone());
    let recorder = create_recorder(&cfg.recorder, global.clone(), sink, group_stores).unwrap();

    let traj = Trajectory {
        session_id: "rec-group-session".to_string(),
        group: "g1".to_string(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: "hello group".to_string(),
            has_tools: false,
        },
        request_raw: None,
        chunks: vec![ChunkRecord {
            delta: "A".to_string(),
            ts_ms: 10,
            tool_calls: vec![],
        }],
        ttft_ms: 10,
        tpot_ms: Some(20),
        finish_reason: Some("stop".to_string()),
    };

    recorder.record_trajectory(traj.clone()).await.unwrap();
    assert_eq!(global.list_meta().unwrap().len(), 1);
    assert_eq!(group_store.list_meta().unwrap().len(), 1);

    recorder.record_trajectory(traj).await.unwrap();
    assert_eq!(
        global
            .get_script("rec-group-session", None)
            .unwrap()
            .meta
            .version,
        2
    );
    assert_eq!(
        group_store
            .get_script("rec-group-session", None)
            .unwrap()
            .meta
            .version,
        2,
        "组目录版本应随全局同步递增"
    );
}

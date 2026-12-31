//! Gateway assembly for end-to-end flows.
use super::{
    config::{base_toml, parse_config},
    upstream::create_test_upstreams,
};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use agent_cassette::common::contracts::protocol::LlmRequest;
use agent_cassette::common::contracts::script::Script;
use agent_cassette::control::account::config::AccountControlConfig;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::create_account_control;
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{Mode, RuntimePolicy};
use agent_cassette::control::script::{create_script_control_with_updates, ScriptControlConfig};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{
    BackendContext, BackendStream, GroupEntry, GroupRouter, LlmBackend,
};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::Gateway;
use agent_cassette::proxy::{create_proxy, Proxy};
use agent_cassette::recorder::create_recorder;
use agent_cassette::replay::create_replay;
use agent_cassette::script_store::{create_store, ScriptStore, ScriptUpdateSink};
use agent_cassette::telemetry::start_telemetry;
use async_trait::async_trait;
/// 转发后端：接入真实 proxy（回放档下不会被调用）。
pub struct ForwardBackend {
    pub proxy: Arc<Proxy>,
}

#[async_trait]
impl LlmBackend for ForwardBackend {
    async fn stream(
        &self,
        ctx: BackendContext,
        _req: LlmRequest,
        raw: serde_json::Value,
    ) -> agent_cassette::common::helpers::error::Result<BackendStream> {
        let stream = self
            .proxy
            .router()
            .forward(
                &ctx.session_id,
                &ctx.request_id,
                &ctx.group,
                ctx.force_recording,
                raw,
            )
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}

pub async fn wait_ready(base: &str) {
    let client = reqwest::Client::new();
    for _ in 0..100 {
        if client.get(format!("{base}/healthz")).send().await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("gateway did not become ready at {base}");
}

pub async fn start_gateway(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
) -> String {
    start_gateway_with_provider(
        scripts_root,
        telemetry_path,
        port,
        shaping_mode,
        scripts,
        None,
    )
    .await
}

pub async fn start_gateway_with_provider(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
    provider: Option<agent_cassette::proxy::provider::ProviderConfig>,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        shaping_mode,
        scripts,
        provider,
        None,
        None,
        None,
    )
    .await
}

/// AcTrail 行为捕获变体：装配指向 actrailweb API 的捕获客户端。
pub async fn start_gateway_with_actrail(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    scripts: Vec<Script>,
    actrail_api: &str,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        scripts,
        None,
        Some(actrail_api.to_string()),
        None,
        None,
    )
    .await
}

/// MCP 网关变体：装配指定磁带根目录的 McpService。
pub async fn start_gateway_with_mcp(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    mcp_root: &std::path::Path,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        Vec::new(),
        None,
        None,
        Some(mcp_root.to_path_buf()),
        None,
    )
    .await
}

/// VCR 变体：装配配置驱动的 VcrService（Host 命中 upstreams 才拦截）。
pub async fn start_gateway_with_vcr(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    scripts: Vec<Script>,
    vcr: agent_cassette::vcr::VcrConfig,
) -> String {
    start_gateway_inner(
        scripts_root,
        telemetry_path,
        port,
        "direct",
        scripts,
        None,
        None,
        None,
        Some(vcr),
    )
    .await
}

async fn start_gateway_inner(
    scripts_root: &std::path::Path,
    telemetry_path: &std::path::Path,
    port: u16,
    shaping_mode: &str,
    scripts: Vec<Script>,
    provider: Option<agent_cassette::proxy::provider::ProviderConfig>,
    actrail_api: Option<String>,
    mcp_root: Option<std::path::PathBuf>,
    vcr_config: Option<agent_cassette::vcr::VcrConfig>,
) -> String {
    // 运行时状态文件与脚本仓库同目录（work 根），测试间隔离。
    let state_file = scripts_root.parent().unwrap().join("control-state.json");
    let raw = base_toml(
        port,
        scripts_root.to_str().unwrap(),
        telemetry_path.to_str().unwrap(),
        shaping_mode,
        state_file.to_str().unwrap(),
    );
    let mut cfg = parse_config(&raw);
    let telemetry = start_telemetry(&cfg.telemetry).unwrap();
    let sink = telemetry.sink();
    let store = create_store(&cfg.script_store).unwrap();
    for s in scripts {
        store.put_script(&s).unwrap();
    }
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let recorder = create_recorder(
        &cfg.recorder,
        store.clone(),
        sink.clone(),
        group_stores.clone(),
        sinks.clone(),
    )
    .unwrap();
    let policy = Arc::new(RwLock::new(RuntimePolicy {
        mode: Mode::Replay,
        ..RuntimePolicy::default()
    }));
    let upstreams = create_test_upstreams(scripts_root.parent().unwrap(), &mut cfg, provider).await;
    let proxy = create_proxy(
        &cfg.proxy,
        upstreams.clone(),
        Some(recorder.recording()),
        Some(recorder.recording_hook()),
        policy.clone(),
        sink.clone(),
    )
    .unwrap();
    let replay = create_replay(&cfg.replay, store.clone(), policy.clone(), sink.clone()).unwrap();
    let default_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
    sinks
        .write()
        .unwrap()
        .insert("default".to_string(), default_sink.clone());
    let governance = proxy.governance();
    let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let default_entry = Arc::new(GroupEntry {
        id: "default".to_string(),
        policy: policy.clone(),
        replay,
        enabled_modes: RwLock::new(cfg.gateway.router.mode_enable.clone()),
        mixed: std::sync::OnceLock::new(),
    });
    let router = Arc::new(GroupRouter::new(default_entry, forward));
    let groups = Arc::new(GroupControl::new(
        router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores.clone(),
        sinks,
    ));
    let auth = create_auth(&cfg.gateway.auth);
    let edge = Arc::new(EdgeTelemetry::new(sink.clone()));
    let state_handle = agent_cassette::control::state::create_state_handle(
        agent_cassette::control::state::StateStore::new(state_file),
        agent_cassette::control::state::ControlState::default(),
    );
    let script_control = create_script_control_with_updates(
        &ScriptControlConfig::default(),
        store.clone(),
        group_stores,
        recorder.hook_plan_admin(),
        Some(sink.clone()),
        Some(default_sink),
    );
    let account_control =
        create_account_control(&AccountControlConfig::default(), create_vault(), upstreams);
    let gateway = Gateway::new(
        &cfg.gateway,
        router,
        groups,
        auth,
        edge,
        governance,
        telemetry.clone(),
        script_control,
        state_handle,
        account_control,
    );
    let gateway = match actrail_api {
        Some(api_url) => gateway.with_actrail_capture(Arc::new(
            agent_cassette::recorder::actrail::ActrailWebClient::new(
                &agent_cassette::recorder::actrail::ActrailCaptureConfig {
                    api_url,
                    timeout_ms: 5000,
                },
            ),
        )),
        None => gateway,
    };
    let gateway = match mcp_root {
        Some(root) => gateway.with_mcp(agent_cassette::mcp::McpService::new(
            agent_cassette::mcp::McpStore::new(root),
            "recorded".to_string(),
        )),
        None => gateway,
    };
    let gateway = match vcr_config {
        Some(config) => {
            let edge = Arc::new(EdgeTelemetry::new(sink.clone()));
            gateway.with_vcr(Arc::new(
                agent_cassette::vcr::VcrService::new(config, edge).unwrap(),
            ))
        }
        None => gateway,
    };
    let gateway = Arc::new(gateway);
    let server = gateway.bind().await.unwrap();
    tokio::spawn(async move {
        let _ = server.serve().await;
    });
    let base = format!("http://127.0.0.1:{port}");
    wait_ready(&base).await;
    base
}

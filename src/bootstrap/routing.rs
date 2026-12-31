use std::sync::{Arc, RwLock};

use crate::common::helpers::error::{Error, Result};
use crate::common::operation_directory::OperationDirectory;
use crate::common::telemetry::sink::TelemetrySink;
use crate::config::AppConfig;
use crate::control::group::GroupControl;
use crate::gateway::router::{GroupEntry, GroupRouter, LlmBackend};
use crate::proxy::{create_proxy, Governance};
use crate::script_store::ScriptUpdateSink;
use crate::upstream::{
    create_upstream_service, CredentialInput, UpstreamInput, UpstreamKind, UpstreamService,
};

use super::forward_backend::ForwardBackend;
use super::policy_state::PolicyState;
use super::recording::RecordingRuntime;

pub(super) struct RoutingRuntime {
    pub router: Arc<GroupRouter>,
    pub groups: Arc<GroupControl>,
    pub governance: Arc<dyn Governance>,
    pub upstreams: Arc<dyn UpstreamService>,
    pub replay_engine: Arc<crate::replay::ReplayEngine>,
}

impl RoutingRuntime {
    pub async fn build(
        config: &AppConfig,
        recording: &RecordingRuntime,
        policy_state: &PolicyState,
        sink: Arc<dyn TelemetrySink>,
        directory: Arc<OperationDirectory>,
    ) -> Result<Self> {
        let upstreams = create_upstream_service(seed_upstream(config), &directory).await?;
        let proxy = create_proxy(
            &config.proxy,
            upstreams.clone(),
            Some(recording.recorder.recording()),
            Some(recording.recorder.recording_hook()),
            policy_state.policy.clone(),
            sink.clone(),
        )?;
        let probe = proxy.probe_client();
        let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend {
            proxy: proxy.clone(),
        });
        let replay = crate::replay::create_replay_with_probe_and_fallback_in(
            &config.replay,
            recording.store.clone(),
            policy_state.policy.clone(),
            sink.clone(),
            Some(probe.clone()),
            Some(forward.clone()),
            &directory,
        )?;
        // 回放轨迹直推：复用录制 actrail 配置，source 标注 -replay 以便
        // receiver 端区分两条轨迹，逐轮对比观测回放确定性。
        {
            let mut actrail = config.recorder.actrail.clone();
            if actrail.enabled {
                actrail.source = format!("{}-replay", actrail.source);
                replay.set_actrail(crate::recorder::actrail::ActrailExporter::new(actrail));
            }
        }
        let update_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
        let replay_engine = replay.clone();
        recording
            .update_sinks
            .write()
            .map_err(|_| Error::Internal("update sinks lock poisoned".into()))?
            .insert("default".to_string(), update_sink);

        let governance = proxy.governance();
        if let Some(config) = policy_state.snapshot.governance.clone() {
            governance.update(config)?;
        }
        let default_group = Arc::new(GroupEntry {
            id: "default".to_string(),
            policy: policy_state.policy.clone(),
            replay,
            enabled_modes: RwLock::new(
                policy_state
                    .snapshot
                    .default_mode_enable
                    .clone()
                    .unwrap_or_else(|| config.gateway.router.mode_enable.clone()),
            ),
            mixed: std::sync::OnceLock::new(),
        });
        let router = Arc::new(GroupRouter::new(default_group, forward.clone()));
        let groups = Arc::new(GroupControl::with_probe_and_fallback_in(
            router.clone(),
            config.replay.clone(),
            sink,
            recording.store.clone(),
            recording.group_stores.clone(),
            recording.update_sinks.clone(),
            Some(probe),
            directory,
            Some(forward.clone()),
        ));
        for (id, group_config) in &policy_state.snapshot.groups {
            groups.create(Some(id.clone()), group_config)?;
        }
        Ok(Self {
            router,
            groups,
            governance,
            upstreams,
            replay_engine,
        })
    }
}

fn seed_upstream(config: &AppConfig) -> Option<UpstreamInput> {
    let provider = &config.proxy.provider;
    let kind = if provider.provider.eq_ignore_ascii_case("anthropic") {
        UpstreamKind::Anthropic
    } else {
        UpstreamKind::OpenaiCompatible
    };
    (provider.api_base != "CHANGE_ME").then(|| UpstreamInput {
        id: "default".to_owned(),
        name: Some(provider.provider.clone()),
        kind,
        base_url: provider.api_base.clone(),
        default_model: provider.model.clone(),
        credential: Some(CredentialInput::Environment {
            name: provider.api_key_env.clone(),
        }),
        enabled: true,
        make_default: true,
    })
}

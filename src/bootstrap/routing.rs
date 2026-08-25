use std::sync::{Arc, RwLock};

use crate::common::helpers::error::{Error, Result};
use crate::common::operation_directory::OperationDirectory;
use crate::common::telemetry::sink::TelemetrySink;
use crate::config::AppConfig;
use crate::control::group::GroupControl;
use crate::gateway::router::{GroupEntry, GroupRouter, LlmBackend};
use crate::proxy::{create_proxy, Governance};
use crate::replay::create_replay_with_probe_in;
use crate::script_store::ScriptUpdateSink;

use super::forward_backend::ForwardBackend;
use super::policy_state::PolicyState;
use super::recording::RecordingRuntime;

pub(super) struct RoutingRuntime {
    pub router: Arc<GroupRouter>,
    pub groups: Arc<GroupControl>,
    pub governance: Arc<dyn Governance>,
}

impl RoutingRuntime {
    pub fn build(
        config: &AppConfig,
        recording: &RecordingRuntime,
        policy_state: &PolicyState,
        sink: Arc<dyn TelemetrySink>,
        directory: Arc<OperationDirectory>,
    ) -> Result<Self> {
        let proxy = create_proxy(
            &config.proxy,
            Some(recording.recorder.recording()),
            Some(recording.recorder.recording_hook()),
            policy_state.policy.clone(),
            sink.clone(),
        )?;
        let probe = proxy.probe_client();
        let replay = create_replay_with_probe_in(
            &config.replay,
            recording.store.clone(),
            policy_state.policy.clone(),
            sink.clone(),
            Some(probe.clone()),
            &directory,
        )?;
        let update_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
        recording
            .update_sinks
            .write()
            .map_err(|_| Error::Internal("update sinks lock poisoned".into()))?
            .insert("default".to_string(), update_sink);

        let governance = proxy.governance();
        if let Some(config) = policy_state.snapshot.governance.clone() {
            governance.update(config)?;
        }
        let forward: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
        let default_group = Arc::new(GroupEntry {
            id: "default".to_string(),
            policy: policy_state.policy.clone(),
            replay,
            enabled_modes: RwLock::new(config.gateway.router.mode_enable.clone()),
            mixed: std::sync::OnceLock::new(),
        });
        let router = Arc::new(GroupRouter::new(default_group, forward));
        let groups = Arc::new(GroupControl::with_probe_in(
            router.clone(),
            config.replay.clone(),
            sink,
            recording.store.clone(),
            recording.group_stores.clone(),
            recording.update_sinks.clone(),
            Some(probe),
            directory,
        ));
        for (id, group_config) in &policy_state.snapshot.groups {
            groups.create(Some(id.clone()), group_config)?;
        }
        Ok(Self {
            router,
            groups,
            governance,
        })
    }
}

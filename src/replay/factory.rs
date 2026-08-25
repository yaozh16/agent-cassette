use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::LlmBackend;
use crate::script_store::ScriptStore;

use super::{ProbeClient, ReplayConfig, ReplayEngine};

pub fn create_replay(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
) -> Result<Arc<ReplayEngine>> {
    create_replay_with_probe(cfg, store, policy, sink, None)
}

pub fn create_replay_with_probe(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
    probe_client: Option<Arc<dyn ProbeClient>>,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::with_probe(cfg, store, policy, sink, probe_client).map(Arc::new)
}

pub fn create_replay_with_probe_in(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
    probe_client: Option<Arc<dyn ProbeClient>>,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::with_probe_in(cfg, store, policy, sink, probe_client, directory).map(Arc::new)
}

pub fn create_replay_with_fallback(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
    probe_client: Option<Arc<dyn ProbeClient>>,
    fallback: Option<Arc<dyn LlmBackend>>,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::with_fallback(cfg, store, policy, sink, probe_client, fallback).map(Arc::new)
}

pub fn create_replay_with_probe_and_fallback_in(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
    probe_client: Option<Arc<dyn ProbeClient>>,
    fallback: Option<Arc<dyn LlmBackend>>,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::with_probe_and_fallback_in(
        cfg,
        store,
        policy,
        sink,
        probe_client,
        fallback,
        directory,
    )
    .map(Arc::new)
}

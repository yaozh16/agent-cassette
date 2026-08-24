//! 回放引擎。

use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::script_store::ScriptStore;

pub mod calibrate;
pub mod config;
pub mod engine;
pub mod fault;
pub mod hook;
pub mod matcher;
pub mod probe;
pub mod rng;
pub mod script;
pub mod shaping;
pub mod telemetry;

pub use calibrate::*;
pub use config::*;
pub use engine::*;
pub use probe::ProbeClient;

pub fn create_replay(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
) -> Result<Arc<ReplayEngine>> {
    create_replay_with_probe(cfg, store, policy, sink, None)
}

/// 带探针回调端口的回放引擎（replay-proxy 探针同步回放）。
pub fn create_replay_with_probe(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
    probe_client: Option<Arc<dyn ProbeClient>>,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::with_probe(cfg, store, policy, sink, probe_client).map(Arc::new)
}

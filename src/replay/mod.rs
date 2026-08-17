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
pub mod matcher;
pub mod rng;
pub mod script;
pub mod shaping;
pub mod telemetry;

pub use calibrate::*;
pub use config::*;
pub use engine::*;

pub fn create_replay(
    cfg: &ReplayConfig,
    store: Arc<dyn ScriptStore>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
) -> Result<Arc<ReplayEngine>> {
    ReplayEngine::new(cfg, store, policy, sink).map(Arc::new)
}

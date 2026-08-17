//! 录制与剧本生产服务。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;

use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::TelemetrySink;
use crate::script_store::{ScriptStore, ScriptUpdateSink};

pub mod builder;
pub mod config;
pub mod format;
pub mod session;
pub mod telemetry;
pub mod trim;
pub mod version;

pub use builder::*;
pub use config::*;
pub use format::*;
pub use session::*;
pub use trim::*;
pub use version::*;

/// proxy 侧录制模式所依赖的录制接口（依赖倒置：实现方在 recorder，调用方在 proxy）。
#[async_trait]
pub trait SessionRecording: Send + Sync {
    async fn record_trajectory(&self, traj: Trajectory) -> Result<Script>;
}

pub fn create_recorder(
    cfg: &RecorderConfig,
    store: Arc<dyn ScriptStore>,
    sink: Arc<dyn TelemetrySink>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
) -> Result<Arc<dyn SessionRecording>> {
    let recorder = session::SessionRecorder::new(cfg, store, sink, group_stores, sinks)?;
    Ok(recorder)
}

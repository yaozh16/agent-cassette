use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::operation_directory::OperationDirectory;
use crate::common::telemetry::sink::TelemetrySink;
use crate::config::AppConfig;
use crate::recorder::{create_recorder_in, RecorderHandles};
use crate::script_store::{create_store_in, ScriptStore, ScriptUpdateSink};

pub(super) struct RecordingRuntime {
    pub store: Arc<dyn ScriptStore>,
    pub group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    pub update_sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    pub recorder: RecorderHandles,
}

impl RecordingRuntime {
    pub fn start(
        config: &AppConfig,
        sink: Arc<dyn TelemetrySink>,
        directory: &OperationDirectory,
    ) -> Result<Self> {
        let store = create_store_in(&config.script_store, directory)?;
        let group_stores = Arc::new(RwLock::new(HashMap::new()));
        let update_sinks = Arc::new(RwLock::new(HashMap::new()));
        let recorder = create_recorder_in(
            &config.recorder,
            store.clone(),
            sink,
            group_stores.clone(),
            update_sinks.clone(),
            directory,
        )?;
        Ok(Self {
            store,
            group_stores,
            update_sinks,
            recorder,
        })
    }
}

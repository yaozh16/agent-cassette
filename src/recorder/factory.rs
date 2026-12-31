use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::hook_execution::{create_hook_execution, create_hook_execution_in};
use crate::common::telemetry::sink::TelemetrySink;
use crate::script_store::{ScriptStore, ScriptUpdateSink};

use super::hook::{
    create_scheduled_hook_store, create_scheduled_hook_store_in, HookPlanAdmin, HookSchedule,
    RecorderHookCoordinator, RecordingHook,
};
use super::{RecorderConfig, SessionRecording};

pub struct RecorderHandles {
    recording: Arc<dyn SessionRecording>,
    recording_hook: Arc<dyn RecordingHook>,
    hook_plan_admin: Arc<dyn HookPlanAdmin>,
}

impl RecorderHandles {
    pub fn recording(&self) -> Arc<dyn SessionRecording> {
        Arc::clone(&self.recording)
    }

    pub fn recording_hook(&self) -> Arc<dyn RecordingHook> {
        Arc::clone(&self.recording_hook)
    }

    pub fn hook_plan_admin(&self) -> Arc<dyn HookPlanAdmin> {
        Arc::clone(&self.hook_plan_admin)
    }
}

pub fn create_recorder(
    config: &RecorderConfig,
    store: Arc<dyn ScriptStore>,
    sink: Arc<dyn TelemetrySink>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
) -> Result<RecorderHandles> {
    create_recorder_internal(config, store, sink, group_stores, sinks, None)
}

pub fn create_recorder_in(
    config: &RecorderConfig,
    store: Arc<dyn ScriptStore>,
    sink: Arc<dyn TelemetrySink>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Result<RecorderHandles> {
    create_recorder_internal(config, store, sink, group_stores, sinks, Some(directory))
}

fn create_recorder_internal(
    config: &RecorderConfig,
    store: Arc<dyn ScriptStore>,
    sink: Arc<dyn TelemetrySink>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>>,
    directory: Option<&crate::common::operation_directory::OperationDirectory>,
) -> Result<RecorderHandles> {
    let recording = super::session::SessionRecorder::new(config, store, sink, group_stores, sinks)?;
    let hook_store = match directory {
        Some(directory) => create_scheduled_hook_store_in(&config.hook.store, directory)?,
        None => create_scheduled_hook_store(&config.hook.store)?,
    };
    let schedule = HookSchedule::new(hook_store);
    let execution = match directory {
        Some(directory) => create_hook_execution_in(&config.hook.execution, directory),
        None => create_hook_execution(&config.hook.execution),
    };
    let coordinator = Arc::new(RecorderHookCoordinator::new(schedule, execution));
    let recording_hook: Arc<dyn RecordingHook> = coordinator.clone();
    let hook_plan_admin: Arc<dyn HookPlanAdmin> = coordinator;
    Ok(RecorderHandles {
        recording,
        recording_hook,
        hook_plan_admin,
    })
}

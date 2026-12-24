//! Inline task template supplied by the lifecycle controller.
use crate::workload::runtime::Runtime;
use serde::{Deserialize, Serialize};
use std::num::NonZeroUsize;

#[derive(Deserialize, Serialize)]
pub(crate) struct LifecycleJob {
    pub job_template: Template,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Template {
    pub name: String,
    pub runtime: Runtime,
    pub lifecycle: Config,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Config {
    pub templates: Vec<String>,
    pub batch_size: NonZeroUsize,
    pub rounds: usize,
    pub request_timeout_sec: u64,
    pub sandbox_timeout_sec: u64,
    pub wait_for_release: bool,
}

//! Apply per-job overrides to the saved template before enqueueing.
use crate::workload::{
    dataset::{Dataset, WorkloadProfile},
    execution::{ReplayOptions, Sandbox},
    observation::{Measurement, Observation},
    runtime::{Resources, Runtime},
};
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
pub(crate) struct JobTemplate {
    pub name: String,
    pub runtime: Runtime,
    #[serde(default)]
    pub resources: Resources,
    #[serde(default)]
    pub sandbox: Sandbox,
    #[serde(default)]
    pub replay: ReplayOptions,
    #[serde(default)]
    pub measurement: Measurement,
    #[serde(default)]
    pub scheduling: Scheduling,
    #[serde(default)]
    pub observation: Observation,
}
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Scheduling {
    pub allocation_strategy: String,
    pub shard_size: usize,
    pub running_concurrency: Option<usize>,
    pub concurrency: usize,
}
impl Default for Scheduling {
    fn default() -> Self {
        Self {
            allocation_strategy: "static".into(),
            shard_size: 32,
            running_concurrency: None,
            concurrency: 1,
        }
    }
}
#[derive(Deserialize, Serialize)]
pub(crate) struct Job {
    pub job_template: JobTemplate,
    pub workload_profile: WorkloadProfile,
    pub dataset: Dataset,
    pub concurrency: usize,
    pub estimates: BTreeMap<String, f64>,
}
impl Job {
    pub fn quick(&self) -> bool {
        self.job_template.measurement.mode == "quick"
    }
}

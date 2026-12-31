use super::{Job, JobTemplate};
use crate::common::helpers::merge::merge;
use crate::workload::{
    dataset::WorkloadProfile,
    job::Plan,
    storage::{read, Result, Store},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub(crate) struct JobRequest {
    job_template: String,
    workload_profile: String,
    concurrency: Option<usize>,
    measurement: Option<Value>,
    scheduling: Option<Value>,
    #[serde(default)]
    estimates: std::collections::BTreeMap<String, f64>,
}
impl JobRequest {
    pub(crate) fn plan(self, store: &Store) -> Result<Plan> {
        let mut config: Value = read(store.path("templates", &self.job_template))?;
        for (key, patch) in [
            ("measurement", self.measurement),
            ("scheduling", self.scheduling),
        ] {
            if let Some(patch) = patch {
                merge(&mut config[key], patch)
            }
        }
        let template: JobTemplate = serde_json::from_value(config)?;
        let workload: WorkloadProfile = read(store.path("profiles", &self.workload_profile))?;
        let dataset = read(store.path("datasets", &workload.dataset))?;
        let concurrency = self.concurrency.unwrap_or(template.scheduling.concurrency);
        Plan::build(Job {
            job_template: template,
            workload_profile: workload,
            dataset,
            concurrency,
            estimates: self.estimates,
        })
    }
}

// Preview can also plan unsaved input, without touching the catalog.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Preview {
    Registered(JobRequest),
    Draft(Job),
}

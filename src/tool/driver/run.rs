//! 各实例共享只读 trace，调度与测量使用独立的单调时钟。
use super::super::{contracts::Execution, trace::Call};
use crate::common::helpers::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::{sync::watch, task::JoinSet, time::Instant};
use uuid::Uuid;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spec {
    pub trace_id: Uuid,
    #[serde(default = "one")]
    pub instances: u32,
    pub concurrency: Option<u32>,
    pub fixed_interval_ms: Option<u32>,
}
fn one() -> u32 {
    1
}
#[derive(Clone, Serialize, Default)]
pub(crate) struct Status {
    state: &'static str,
    started: u64,
    completed: u64,
    errors: u64,
    elapsed_us: u64,
    execution_us: u64,
    dispatch_late_us: u64,
}
pub(super) struct Run {
    status: Mutex<Status>,
    cancel: watch::Sender<bool>,
}
impl Run {
    pub(super) fn started(&self, late_us: u64) {
        let mut status = self.status.lock().unwrap();
        status.started += 1;
        status.dispatch_late_us += late_us;
    }
    pub(super) fn finished(&self, elapsed_us: u64, success: bool) {
        let mut status = self.status.lock().unwrap();
        status.completed += 1;
        status.execution_us += elapsed_us;
        status.errors += u64::from(!success);
    }
}
#[derive(Default)]
pub(crate) struct Runs(Mutex<HashMap<Uuid, Arc<Run>>>);
impl Runs {
    pub fn status(&self, id: Uuid, cancel: bool) -> Result<Status> {
        let map = self.0.lock().unwrap();
        let run = map
            .get(&id)
            .ok_or_else(|| Error::NotFound("tool run".into()))?;
        if cancel {
            run.cancel.send_replace(true);
        }
        let status = run.status.lock().unwrap().clone();
        Ok(status)
    }
    pub fn start(
        &self,
        spec: Spec,
        calls: Vec<Arc<Call>>,
        targets: Vec<Arc<dyn Execution>>,
        telemetry: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
    ) -> Result<Uuid> {
        if !(1..=1024).contains(&spec.instances) {
            return Err(Error::Invalid("instances must be 1..1024".into()));
        }
        if targets.is_empty() {
            return Err(Error::Invalid(
                "configure tool.protocol.targets for real execution".into(),
            ));
        }
        let capacity = super::schedule::Capacity::for_run(&spec, &calls)?;
        let id = Uuid::new_v4();
        let (cancel, mut signal) = watch::channel(false);
        let run = Arc::new(Run {
            status: Mutex::new(Status {
                state: "running",
                ..Status::default()
            }),
            cancel,
        });
        self.0.lock().unwrap().insert(id, run.clone());
        tokio::spawn(async move {
            let epoch = Instant::now();
            let schedule = async {
                let mut jobs = JoinSet::new();
                let calls = Arc::new(calls);
                let permits = Arc::new(tokio::sync::Semaphore::new(capacity.calls));
                let admission = Arc::new(tokio::sync::Semaphore::new(capacity.instances));
                let spec = Arc::new(spec);
                for index in 0..spec.instances {
                    let instance = Arc::new(super::instance::Instance {
                        id: index,
                        run_id: id,
                        run: run.clone(),
                        sink: telemetry.clone(),
                        target: targets[index as usize % targets.len()].clone(),
                        permits: permits.clone(),
                    });
                    let slot = admission
                        .clone()
                        .acquire_owned()
                        .await
                        .expect("run owns admission");
                    let (spec, calls) = (spec.clone(), calls.clone());
                    jobs.spawn(async move {
                        let _slot = slot;
                        instance.play(spec, calls, epoch).await;
                    });
                }
                while jobs.join_next().await.is_some() {}
            };
            let state =
                tokio::select! { biased; _=signal.changed()=>"cancelled",_=schedule=>"finished" };
            let mut s = run.status.lock().unwrap();
            s.state = state;
            s.elapsed_us = epoch.elapsed().as_micros() as u64;
        });
        Ok(id)
    }
}

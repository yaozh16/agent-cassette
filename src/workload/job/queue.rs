//! Run queued jobs sequentially and recover interrupted jobs on startup.
use super::{
    super::{
        execution::AgentEnvClient,
        job::contracts::{Job, JobTemplate},
        observation::{now, Measurement, Progress},
        runtime::Environment,
        storage::{save, JobStore, Result},
    },
    lifecycle::LifecycleJob,
    Plan,
};
use crate::common::telemetry::sink::TelemetrySink;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use tokio::sync::mpsc;

type Active = Arc<Mutex<BTreeMap<u64, Arc<Progress>>>>;
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum QueuedJob {
    Lifecycle(LifecycleJob),
    Replay(Job),
}
pub(crate) struct Queue {
    store: Arc<JobStore>,
    sink: Arc<dyn TelemetrySink>,
    active: Active,
    next: Mutex<u64>,
    sender: mpsc::UnboundedSender<Arc<Progress>>,
}
impl Queue {
    async fn recover(store: &Arc<JobStore>, id: u64) -> Result<()> {
        let mut data = store.status(id)?;
        let mut job: Value = store.input(id)?;
        let template: JobTemplate = serde_json::from_value(job["job_template"].take())?;
        let result = if data["status"] == "queued" {
            Ok(())
        } else {
            async {
                let mut env = Environment::restore(&template.runtime, store.clone(), id)?;
                let result = async {
                    if env.owns_service() || template.runtime.server.is_none() {
                        AgentEnvClient::new(
                            &template.runtime,
                            &template.replay,
                            env.key.as_deref(),
                        )?
                        .cleanup(id, || {})
                        .await?;
                    }
                    Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
                }
                .await;
                env.stop()?;
                result
            }
            .await
        };
        data["status"] = json!("interrupted");
        data["phase"] = json!("finished");
        data["measurement_complete"] = json!(false);
        data["cleanup_succeeded"] = json!(result.is_ok());
        if template.measurement.mode == "quick" {
            data["remaining_sec"] = json!(0);
        }
        if let Err(e) = result {
            data["error"] = json!(e.to_string())
        } else {
            data["live_sandboxes"] = json!(0);
            if let Some(cleaning) = data.pointer_mut("/tasks/cleaning") {
                *cleaning = json!(0);
            }
        }
        let finished_at = now() as u64;
        data["finished_at"] = json!(finished_at);
        save(&store.directory(id).join("report.json"), &data)?;
        store.finish(id, data, finished_at)
    }

    pub async fn open(store: Arc<JobStore>, sink: Arc<dyn TelemetrySink>) -> Result<Self> {
        let active: Active = Arc::default();
        let (sender, mut rx) = mpsc::unbounded_channel::<Arc<Progress>>();
        let next = Mutex::new(store.next_id()?);
        for id in store.pending()? {
            if let Err(error) = Self::recover(&store, id).await {
                tracing::warn!(job_id = id, %error, "cannot recover historical workload");
            }
        }
        let running = active.clone();
        tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                let result = async {
                    if !p.prepare()? {
                        return Ok(());
                    }
                    match p.store.input(p.id)? {
                        QueuedJob::Lifecycle(job) => job.execute(&p).await,
                        QueuedJob::Replay(job) => Plan::build(job)?.execute(&p).await,
                    }
                }
                .await;
                if let Err(e) = result {
                    let _ = p.complete(Err(e), Value::Null);
                }
                running.lock().unwrap().remove(&p.id);
            }
        });
        Ok(Self {
            store,
            active,
            next,
            sink,
            sender,
        })
    }
    pub fn submit(&self, plan: Plan) -> Result<Value> {
        self.enqueue(QueuedJob::Replay(plan.job), plan.planned)
    }
    pub fn lifecycle(&self, job: LifecycleJob) -> Result<Value> {
        let cfg = &job.job_template.lifecycle;
        let planned = cfg.templates.len() * 4 * cfg.rounds;
        self.enqueue(QueuedJob::Lifecycle(job), Some(planned))
    }
    fn enqueue(&self, job: QueuedJob, planned: Option<usize>) -> Result<Value> {
        let mut next = self.next.lock().unwrap();
        let id = *next;
        let measurement;
        let (name, profile, mode, concurrency) = match &job {
            QueuedJob::Replay(j) => (
                &j.job_template.name,
                Some(j.workload_profile.name.as_str()),
                &j.job_template.measurement,
                j.concurrency,
            ),
            QueuedJob::Lifecycle(j) => {
                let t = &j.job_template;
                measurement = Measurement {
                    mode: "lifecycle".into(),
                    repeats: t.lifecycle.rounds,
                    ..Measurement::default()
                };
                (&t.name, None, &measurement, t.lifecycle.batch_size.get())
            }
        };
        let p = Arc::new(Progress::new(
            self.store.clone(),
            id,
            name,
            profile,
            mode,
            concurrency,
            planned,
            self.sink.clone(),
        ));
        self.store
            .submit(id, &job, p.state.lock().unwrap().view())?;
        *next += 1;
        p.event("queued", "queued");
        self.active.lock().unwrap().insert(id, p.clone());
        self.sender.send(p).map_err(|_| "queue offline")?;
        Ok(json!({"job_id":id,"status":"queued"}))
    }
    pub fn release(&self, id: u64) -> Result<Value> {
        let active = self.active.lock().unwrap();
        let p = active.get(&id).ok_or("job is no longer active")?;
        p.release.notify_one();
        Ok(json!({"job_id": id}))
    }
    pub fn get(&self, id: u64) -> Result<Value> {
        if let Some(p) = self.active.lock().unwrap().get(&id) {
            return Ok(p.state.lock().unwrap().view());
        }
        self.store.status(id)
    }
    pub fn window(&self, id: u64) -> Result<Value> {
        if let Some(p) = self.active.lock().unwrap().get(&id) {
            return Ok(p.state.lock().unwrap().window_data());
        }
        Ok(self
            .store
            .records(id, "observation/windows.jsonl", 0, usize::MAX)?
            .pop()
            .unwrap_or_default())
    }
    pub fn jobs(&self, after: u64, limit: usize) -> Result<Vec<Value>> {
        let mut rows = self.store.page(after, limit)?;
        // Read current counters only for active jobs in this page.
        let active = self.active.lock().unwrap();
        for row in &mut rows {
            if let Some(p) = row["job_id"].as_u64().and_then(|id| active.get(&id)) {
                *row = p.state.lock().unwrap().view();
            }
        }
        Ok(rows)
    }
    pub fn signal(&self, id: u64, finish: bool, end: Option<u64>) -> Result<Value> {
        let mut active = self.active.lock().unwrap();
        let p = active.get(&id).ok_or("job is no longer active")?.clone();
        let mut s = p.state.lock().unwrap();
        let queued = s.status["status"] == "queued";
        if finish {
            let seconds = s.complete_seconds();
            s.finish = Some(end.unwrap_or(seconds).min(seconds));
        } else {
            s.status["cancelled"] = json!(true)
        }
        p.stop.send_replace(true);
        drop(s);
        if queued {
            p.complete(Ok(()), Value::Null)?;
            active.remove(&id);
        }
        let view = p.state.lock().unwrap().view();
        Ok(view)
    }
}

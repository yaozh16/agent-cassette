//! Aggregate task timings and complete seconds without logging guest output.
use super::super::{
    observation::Measurement,
    storage::{append, save, JobStore, Result},
};
use super::metrics::{Bucket, Counts, ShardMetrics, Timing};
use crate::common::{
    contracts::telemetry::event::TelemetryEvent,
    helpers::time::{Clock, SystemClock},
    telemetry::sink::TelemetrySink,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::watch;

pub(crate) fn now() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
#[derive(Default, Serialize)]
pub(crate) struct ReplayTask {
    pub repeat: usize,
    pub task_index: usize,
    pub trace: String,
    pub sandbox_template: String,
    pub occurrence: usize,
    pub sandbox_create_completed_at: Option<f64>,
    pub sandbox_deleted_at: Option<f64>,
    pub commands: u64,
    pub failed_commands: u64,
    pub elapsed_sec: f64,
    pub replay_completed: bool,
    pub cleanup_succeeded: bool,
    pub error: Option<String>,
    pub truncated: bool,
    pub succeeded: bool,
    pub requested_delay_sec: f64,
    pub actual_delay_sec: f64,
    pub api_summary: BTreeMap<&'static str, Timing>,
    pub failures: Vec<Value>,
}
pub(crate) struct Progress {
    sink: Arc<dyn TelemetrySink>,
    pub store: Arc<JobStore>,
    pub dir: PathBuf,
    pub id: u64,
    pub stop: watch::Sender<bool>,
    pub release: tokio::sync::Notify,
    pub state: Mutex<State>,
    result_writer: Mutex<()>,
}
pub(crate) struct State {
    start: Instant,
    origin: Instant,
    wall: f64,
    window: u64,
    pub finish: Option<u64>,
    pub status: Value,
    pub repeat: usize,
    live: usize,
    peak: usize,
    pub cleaning: usize,
    succeeded: usize,
    failed: usize,
    truncated: usize,
    elapsed: Vec<f64>,
    requested: f64,
    actual: f64,
    counts: Counts,
    buckets: Vec<Bucket>,
    covered: usize,
    visits: BTreeSet<usize>,
    batch_start: usize,
    success_start: usize,
    shards: Vec<Arc<ShardMetrics>>,
    timings: BTreeMap<&'static str, Timing>,
    windows: Vec<Value>,
    batches: Vec<Value>,
    pub cleanup_errors: Vec<String>,
    pub timed_out: bool,
}
impl Progress {
    pub fn new(
        store: Arc<JobStore>,
        id: u64,
        job_template: &str,
        workload_profile: Option<&str>,
        measurement: &Measurement,
        concurrency: usize,
        planned: Option<usize>,
        sink: Arc<dyn TelemetrySink>,
    ) -> Self {
        let start = Instant::now();
        let status = json!({"job_id":id,"status":"queued","phase":"queued","job_template":job_template,
            "workload_profile":workload_profile,"measurement":measurement,"concurrency":concurrency,
            "tasks":{"planned":planned},"submitted_at":now()});
        Self {
            dir: store.directory(id),
            store,
            id,
            stop: watch::channel(false).0,
            release: tokio::sync::Notify::new(),
            sink,
            result_writer: Mutex::new(()),
            state: Mutex::new(State {
                start,
                origin: start,
                status,
                wall: 0.,
                window: 0,
                finish: None,
                repeat: 0,
                live: 0,
                peak: 0,
                cleaning: 0,
                succeeded: 0,
                failed: 0,
                truncated: 0,
                elapsed: vec![],
                requested: 0.,
                actual: 0.,
                counts: Counts::default(),
                buckets: vec![],
                covered: 0,
                visits: BTreeSet::new(),
                batch_start: 0,
                success_start: 0,
                shards: vec![],
                timings: BTreeMap::new(),
                windows: vec![],
                batches: vec![],
                cleanup_errors: vec![],
                timed_out: false,
            }),
        }
    }
    pub fn prepare(&self) -> Result<bool> {
        let mut s = self.state.lock().unwrap();
        if self.stopped() {
            return Ok(false);
        }
        s.start = Instant::now();
        s.status["status"] = json!("preparing");
        s.status["phase"] = json!("loading");
        self.store.update(self.id, s.view())?;
        Ok(true)
    }
    pub fn phase(&self, status: &str, phase: &str) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.status["status"] = json!(status);
        s.status["phase"] = json!(phase);
        self.event(status, phase);
        self.store.update(self.id, s.view())
    }
    pub fn event(&self, status: &str, phase: &str) {
        self.sink.emit(TelemetryEvent {
            ts_us: SystemClock.now_us(),
            session_id: format!("workload-{}", self.id),
            request_id: String::new(),
            container: "workload".into(),
            kind: status.into(),
            group: "default".into(),
            detail: json!({"job_id":self.id,"phase":phase}),
        });
    }
    pub fn stopped(&self) -> bool {
        *self.stop.borrow()
    }
    pub async fn interrupted(&self) {
        let mut rx = self.stop.subscribe();
        let _ = rx.wait_for(|v| *v).await;
    }
    pub fn shard_metrics(&self) -> Arc<ShardMetrics> {
        let shard = Arc::new(ShardMetrics::default());
        self.state.lock().unwrap().shards.push(shard.clone());
        shard
    }
    pub fn record(&self, task: ReplayTask) -> Result<()> {
        {
            let _writer = self.result_writer.lock().unwrap();
            append(&self.dir.join("tasks/results.jsonl"), &task)?;
        }
        let mut s = self.state.lock().unwrap();
        s.actual += task.actual_delay_sec;
        s.requested += task.requested_delay_sec;
        if task.truncated {
            s.truncated += 1;
            return Ok(());
        }
        if task.succeeded {
            s.succeeded += 1;
            s.elapsed.push(task.elapsed_sec);
            s.count("traces")
        } else {
            s.failed += 1;
            s.count("failed_traces")
        }
        Ok(())
    }
}
impl State {
    pub fn requests(&mut self, completed: usize, failed: usize) {
        self.succeeded += completed - failed;
        self.failed += failed;
    }
    pub fn begin(&mut self, measurement: &Measurement, repeat: usize) {
        self.repeat = repeat;
        self.wall = now();
        self.batch_start = self.succeeded + self.failed;
        self.success_start = self.succeeded;
        let m = measurement;
        self.window = if measurement.mode == "quick" {
            m.duration_sec
        } else {
            0
        };
        self.origin = Instant::now()
            + Duration::from_secs(if measurement.mode == "quick" {
                m.warmup_sec
            } else {
                0
            });
        self.buckets = vec![Bucket::default(); self.window as usize];
        for shard in &self.shards {
            shard.begin(self.origin, self.buckets.len());
        }
        self.covered = 0;
        self.truncated = 0;
        self.visits.clear();
        self.finish = None;
    }
    pub fn visit(&mut self, index: usize) {
        self.visits.insert(index + 1);
    }
    pub fn complete_seconds(&self) -> u64 {
        self.origin
            .elapsed()
            .as_secs()
            .min(self.finish.unwrap_or(self.window))
    }
    fn bucket(&mut self) -> Option<&mut Bucket> {
        let elapsed = Instant::now().checked_duration_since(self.origin)?;
        self.buckets.get_mut(elapsed.as_secs() as usize)
    }
    pub fn count(&mut self, key: &str) {
        self.counts.add(key);
        if let Some(b) = self.bucket() {
            b.counts.add(key)
        }
    }
    // Carry sandboxes created during warmup into all overlapping measurement seconds.
    fn carry_live(&mut self) {
        let end = self.complete_seconds() as usize;
        if end > self.covered {
            for b in &mut self.buckets[self.covered..end] {
                b.peak_live = b.peak_live.max(self.live);
            }
            self.covered = end;
        }
    }
    pub fn live(&mut self, created: bool) {
        self.carry_live();
        let prev = self.live;
        if created {
            self.live += 1
        } else {
            self.live = self.live.saturating_sub(1)
        }
        self.peak = self.peak.max(self.live);
        let high = self.live.max(prev);
        if let Some(b) = self.bucket() {
            b.peak_live = b.peak_live.max(high)
        }
    }
    pub fn window_data(&mut self) -> Value {
        self.collect_metrics();
        self.carry_live();
        let end = self.complete_seconds() as usize;
        json!({"repeat":self.repeat,"duration_sec":self.window,"complete_sec":end,"buckets":&self.buckets[..end]})
    }
    pub fn end(&mut self, measurement: &Measurement, concurrency: usize) {
        self.collect_metrics();
        self.carry_live();
        if measurement.mode == "quick" {
            let end = self.complete_seconds();
            let rows = &self.buckets[..end as usize];
            let counts = Counts::sum(rows);
            let peak = rows.iter().map(|b| b.peak_live).max().unwrap_or_default();
            self.windows.push(json!({"counts":counts,"duration_sec":end,"peak_live":peak,
                "truncated":self.truncated,"early_stop":self.finish.is_some(),"visits":self.visits,
                "steps_per_sec":counts.steps as f64/end.max(1) as f64,"traces_per_min":counts.traces as f64*60./end.max(1) as f64}));
        } else {
            let total = self.succeeded + self.failed - self.batch_start;
            let success = self.succeeded - self.success_start;
            let elapsed = self.origin.elapsed().as_secs_f64();
            let busy = self.elapsed[self.success_start..].iter().sum::<f64>();
            self.batches.push(json!({"started_at":self.wall,"completed_at":now(),"total":total,"succeeded":success,
                "elapsed_sec":elapsed,"tasks_per_sec":total as f64/elapsed,"slot_utilization":busy/(concurrency as f64*elapsed)}));
        }
    }
    fn collect_metrics(&mut self) {
        for shard in &self.shards {
            shard.drain(&mut self.timings, &mut self.counts, &mut self.buckets);
        }
    }
    pub fn view(&mut self) -> Value {
        self.collect_metrics();
        let mut v = self.status.clone();
        v["tasks"]["completed"] = json!(self.succeeded + self.failed);
        v["tasks"]["succeeded"] = json!(self.succeeded);
        v["tasks"]["failed"] = json!(self.failed);
        v["tasks"]["cleaning"] = json!(self.cleaning);
        v["live_sandboxes"] = json!(self.live);
        v["peak_live"] = json!(self.peak);
        v["repeat"] = json!(self.repeat);
        v["elapsed_sec"] = json!(if v["status"] == "queued" {
            0.
        } else {
            self.start.elapsed().as_secs_f64()
        });
        v["counts"] = json!(self.counts);
        v["api_summary"] = json!(self.timings);
        if self.window > 0 {
            let end = self.complete_seconds();
            if v["status"] == "running" {
                v["phase"] = json!(if Instant::now() < self.origin {
                    "warmup"
                } else if end == self.window {
                    "cleanup"
                } else {
                    "measuring"
                });
                v["remaining_sec"] = json!((self.origin + Duration::from_secs(self.window))
                    .saturating_duration_since(Instant::now())
                    .as_secs_f64());
            } else {
                v["remaining_sec"] = json!(0);
            }
            v["steps_per_sec"] =
                json!(Counts::sum(&self.buckets[..end as usize]).steps as f64 / end.max(1) as f64);
        }
        v
    }
    pub fn report(&mut self, resources: Value) -> Value {
        let mut report = self.view();
        let times = &mut self.elapsed;
        times.sort_by(f64::total_cmp);
        let n = times.len();
        let percentile = |p: f64| times.get(((n as f64 * p).ceil() as usize).saturating_sub(1));
        report["duration_sec"] = json!({"mean":times.iter().sum::<f64>()/n.max(1) as f64,"p50":percentile(0.5),"p95":percentile(0.95),"max":times.last()});
        report["success_rate"] =
            json!(self.succeeded as f64 / (self.succeeded + self.failed).max(1) as f64);
        report["windows"] = json!(self.windows);
        report["batches"] = json!(self.batches);
        report["requested_delay_sec"] = json!(self.requested);
        report["actual_delay_sec"] = json!(self.actual);
        report["cleanup_errors"] = json!(self.cleanup_errors);
        report["resources"] = resources;
        report
    }
}

impl Progress {
    pub fn complete(&self, outcome: Result<()>, resources: Value) -> Result<()> {
        self.finish(outcome, |state| state.report(resources))
    }
    pub fn lifecycle_report(&self, outcome: Result<()>, journal: Value) -> Result<()> {
        self.finish(outcome, |state| {
            let mut report = state.view();
            report["lifecycle"] = journal;
            report
        })
    }
    fn finish(&self, outcome: Result<()>, report: impl FnOnce(&mut State) -> Value) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        let clean = s.cleanup_errors.is_empty();
        let cancelled = s.status["cancelled"] == true;
        let status = if cancelled {
            "cancelled"
        } else if outcome.is_err() || !clean {
            "failed"
        } else {
            "completed"
        };
        s.status["status"] = json!(status);
        s.status["phase"] = json!("finished");
        s.status["measurement_complete"] =
            json!(!cancelled && outcome.is_ok() && s.finish.is_none());
        s.status["cleanup_succeeded"] = json!(clean);
        if let Err(e) = outcome {
            s.status["error"] = json!(e.to_string())
        }
        let finished_at = now() as u64;
        s.status["finished_at"] = json!(finished_at);
        let report = report(&mut s);
        save(&self.dir.join("report.json"), &report)?;
        self.store.finish(self.id, s.view(), finished_at)?;
        self.event(status, "finished");
        tracing::info!(job_id = self.id, status, "workload job finished");
        Ok(())
    }
}

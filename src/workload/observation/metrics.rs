//! Shards accumulate events locally. Only observations and repeat boundaries merge them.
use super::ReplayTask;
use serde::Serialize;
use std::{collections::BTreeMap, sync::Mutex, time::Instant};

#[derive(Default, Serialize)]
pub(crate) struct Timing {
    count: u64,
    total_sec: f64,
    max_sec: f64,
}
impl Timing {
    fn add(&mut self, sec: f64) {
        self.total_sec += sec;
        self.max_sec = self.max_sec.max(sec);
        self.count += 1
    }
}

#[derive(Default, Serialize, Clone)]
pub(super) struct Counts {
    pub steps: u64,
    nonzero: u64,
    timeouts: u64,
    errors: u64,
    pub traces: u64,
    failed_traces: u64,
}
impl Counts {
    pub fn add(&mut self, key: &str) {
        match key {
            "steps" => self.steps += 1,
            "nonzero" => self.nonzero += 1,
            "timeouts" => self.timeouts += 1,
            "errors" => self.errors += 1,
            "traces" => self.traces += 1,
            _ => self.failed_traces += 1,
        }
    }
    fn merge(&mut self, other: &Self) {
        self.steps += other.steps;
        self.nonzero += other.nonzero;
        self.timeouts += other.timeouts;
        self.errors += other.errors;
        self.traces += other.traces;
        self.failed_traces += other.failed_traces;
    }
    pub fn sum(rows: &[Bucket]) -> Self {
        let mut c = Self::default();
        for b in rows {
            c.merge(&b.counts);
        }
        c
    }
}
#[derive(Default, Serialize, Clone)]
pub(super) struct Bucket {
    pub counts: Counts,
    pub peak_live: usize,
}

type Timings = BTreeMap<&'static str, Timing>;

#[derive(Default)]
struct Pending {
    timings: Timings,
    counts: Counts,
    window: Option<(Instant, usize)>,
    seconds: BTreeMap<usize, Counts>,
}

#[derive(Default)]
pub(crate) struct ShardMetrics(Mutex<Pending>);

impl ShardMetrics {
    pub(super) fn begin(&self, origin: Instant, duration: usize) {
        self.0.lock().unwrap().window = (duration > 0).then_some((origin, duration));
    }

    pub fn record(
        &self,
        task: &mut ReplayTask,
        api: &'static str,
        start: Instant,
        outcome: Option<&str>,
    ) {
        let sec = start.elapsed().as_secs_f64();
        let mut pending = self.0.lock().unwrap();
        task.api_summary.entry(api).or_default().add(sec);
        pending.timings.entry(api).or_default().add(sec);
        if let Some(key) = outcome {
            pending.counts.add(key);
            if let Some((origin, duration)) = pending.window {
                if let Some(elapsed) = Instant::now().checked_duration_since(origin) {
                    let index = elapsed.as_secs() as usize;
                    if index < duration {
                        pending.seconds.entry(index).or_default().add(key);
                    }
                }
            }
        }
    }

    pub(super) fn drain(&self, totals: &mut Timings, counts: &mut Counts, buckets: &mut [Bucket]) {
        let mut pending = self.0.lock().unwrap();
        for (&api, delta) in &mut pending.timings {
            let total = totals.entry(api).or_default();
            total.count += delta.count;
            total.total_sec += delta.total_sec;
            total.max_sec = total.max_sec.max(delta.max_sec);
            *delta = Timing::default();
        }
        counts.merge(&std::mem::take(&mut pending.counts));
        for (index, delta) in std::mem::take(&mut pending.seconds) {
            buckets[index].counts.merge(&delta);
        }
    }
}

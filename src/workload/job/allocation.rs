//! Plan complete weighted cycles and distribute tasks among logical shards.
use super::super::{dataset::Trace, job::contracts::Job, storage::Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) struct Shard {
    pub first: usize,
    pub size: usize,
    pub tasks: Vec<(usize, usize, usize)>,
}
pub(crate) struct Plan {
    pub job: Job,
    pub traces: Vec<Trace>,
    pub cycle: Vec<usize>,
    pub planned: Option<usize>,
}
impl Plan {
    pub fn build(job: Job) -> Result<Self> {
        let mut rows: BTreeMap<_, _> = job
            .dataset
            .load(Some(&job.workload_profile))?
            .into_iter()
            .map(|t| (t.trace.clone(), t))
            .collect();
        let mut traces = vec![];
        for entry in &job.workload_profile.entries {
            traces.push(
                rows.remove(&entry.trace)
                    .ok_or_else(|| format!("missing or duplicate trace {}", entry.trace))?,
            );
        }
        let cycle = job.workload_profile.cycle();
        let m = &job.job_template.measurement;
        let planned = (!job.quick()).then(|| cycle.len() * m.cycles * m.repeats);
        Ok(Self {
            job,
            traces,
            cycle,
            planned,
        })
    }
    pub fn preview(&self) -> Value {
        let sizes: Vec<_> = self.shards().iter().map(|s| s.tasks.len()).collect();
        json!({"concurrency":self.job.concurrency,"planned_tasks":self.planned,"cycle_size":self.cycle.len(),
            "tasks_per_shard":(!self.job.quick()).then_some(sizes),"measurement":self.job.job_template.measurement,"scheduling":self.job.job_template.scheduling})
    }
    pub(super) fn shards(&self) -> Vec<Shard> {
        let n = self.job.concurrency;
        let scheduling = &self.job.job_template.scheduling;
        let size = scheduling.shard_size.max(1);
        let mut shards: Vec<_> = (0..n)
            .step_by(size)
            .map(|i| Shard {
                first: i,
                size: size.min(n - i),
                tasks: Vec::new(),
            })
            .collect();
        let count = if self.job.quick() {
            0
        } else {
            self.cycle.len() * self.job.job_template.measurement.cycles
        };
        let rem = count.checked_rem(n).unwrap_or_default();
        let mut occurrences = vec![0; self.traces.len()];
        let mut tasks: Vec<_> = self
            .cycle
            .iter()
            .copied()
            .cycle()
            .take(count)
            .enumerate()
            .map(|(seq, index)| {
                occurrences[index] += 1;
                (index, seq + 1, occurrences[index])
            })
            .collect();
        match scheduling.allocation_strategy.as_str() {
            "average-time" => {
                let estimates: Vec<_> = self
                    .traces
                    .iter()
                    .map(|t| {
                        self.job.estimates.get(&t.trace).copied().unwrap_or(
                            t.exec_sec + t.delay_sec * self.job.job_template.replay.delay_scale,
                        )
                    })
                    .collect();
                tasks.sort_by(|a, b| estimates[b.0].total_cmp(&estimates[a.0]));
                let mut clocks = vec![0f64; n];
                for task in tasks {
                    let slot = (0..n)
                        .min_by(|&a, &b| clocks[a].total_cmp(&clocks[b]))
                        .unwrap();
                    clocks[slot] += estimates[task.0];
                    shards[slot / size].tasks.push(task);
                }
            }
            strategy => {
                let mut tail: Vec<_> = (0..rem).map(|i| i / size).collect();
                if strategy == "average-count" {
                    let mut quotas: Vec<_> = shards.iter().map(|s| s.size * rem / n).collect();
                    let mut order: Vec<_> = (0..shards.len()).collect();
                    order.sort_by_key(|&i| std::cmp::Reverse(shards[i].size * rem % n));
                    for i in order.into_iter().take(rem - quotas.iter().sum::<usize>()) {
                        quotas[i] += 1
                    }
                    tail = quotas
                        .into_iter()
                        .enumerate()
                        .flat_map(|(i, q)| std::iter::repeat_n(i, q))
                        .collect();
                }
                for (i, task) in tasks.into_iter().enumerate() {
                    let owner = if i >= count - rem {
                        tail[i % n]
                    } else {
                        i % n / size
                    };
                    shards[owner].tasks.push(task);
                }
            }
        }
        shards
    }
}

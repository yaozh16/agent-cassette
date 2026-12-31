//! One Tokio task per shard. Slots within it share a local queue each repeat.
use super::{allocation::Shard, Plan};
use crate::workload::{execution::TaskExecutor, observation::ShardMetrics, storage::Result};
use futures::future::join_all;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

struct QuickCycle {
    order: Arc<[usize]>,
    base: usize,
    concurrency: usize,
}

pub(super) struct ShardExecutor {
    shard: Shard,
    quick: Option<QuickCycle>,
    runner: Arc<TaskExecutor>,
    metrics: Arc<ShardMetrics>,
}

impl Plan {
    pub(super) fn executors(&self, runner: &Arc<TaskExecutor>) -> Vec<Arc<ShardExecutor>> {
        let order: Arc<[usize]> = self.cycle.as_slice().into();
        let concurrency = self.job.concurrency;
        let base = self
            .job
            .job_template
            .measurement
            .base_slots
            .unwrap_or(concurrency);
        self.shards()
            .into_iter()
            .map(|shard| {
                Arc::new(ShardExecutor {
                    shard,
                    quick: self.job.quick().then(|| QuickCycle {
                        order: order.clone(),
                        base,
                        concurrency,
                    }),
                    runner: runner.clone(),
                    metrics: runner.progress.shard_metrics(),
                })
            })
            .collect()
    }
}

impl ShardExecutor {
    async fn run(self: Arc<Self>, repeat: usize) -> Result<()> {
        let next = AtomicUsize::new(0);
        let range = self.shard.first..self.shard.first + self.shard.size;
        let slots = range.map(|slot| {
            let next = &next;
            let worker = &self;
            async move {
                let mut wave = 0;
                while !worker.runner.progress.stopped() {
                    let (index, id, occurrence) = if let Some(q) = &worker.quick {
                        let index = q.order[(slot % q.base + wave * q.base) % q.order.len()];
                        (index, slot + wave * q.concurrency + 1, wave + 1)
                    } else {
                        let pos = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&task) = worker.shard.tasks.get(pos) else {
                            break;
                        };
                        task
                    };
                    worker
                        .runner
                        .task(index, id, occurrence, repeat, &worker.metrics)
                        .await?;
                    wave += 1;
                }
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
            }
        });
        for result in join_all(slots).await {
            result?
        }
        Ok(())
    }

    pub(super) async fn batch(shards: &[Arc<Self>], repeat: usize) -> Result<()> {
        if let [only] = shards {
            return only.clone().run(repeat).await;
        }
        // Drain every shard before propagating errors so no cleanup is detached.
        let workers = shards.iter().map(|s| tokio::spawn(s.clone().run(repeat)));
        for result in join_all(workers).await {
            result??;
        }
        Ok(())
    }
}

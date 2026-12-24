//! Drain every batch before advancing. Retain all sandbox IDs until deletion.
use super::config::{Config, LifecycleJob};
use crate::workload::{
    execution::{AgentEnvClient, ReplayOptions},
    observation::{now, Progress},
    storage::Result,
};
use bytes::Bytes;
use futures::{stream::FuturesUnordered, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Create,
    Pause,
    Resume,
    Delete,
    Cleanup,
}

#[derive(Serialize)]
struct Operation {
    round: usize,
    phase: Phase,
    index: usize,
    template: String,
    sandbox_id: Option<String>,
    started_at: f64,
    elapsed_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

struct Trial<'a> {
    config: &'a Config,
    progress: &'a Progress,
    api: AgentEnvClient,
    metadata: Value,
    create: Vec<Bytes>,
    resume: Bytes,
    live: Vec<Option<String>>,
    operations: Vec<Operation>,
    batches: Vec<Value>,
}

impl LifecycleJob {
    pub async fn execute(self, progress: &Progress) -> Result<()> {
        let template = self.job_template;
        let config = &template.lifecycle;
        let options = ReplayOptions {
            request_timeout_sec: config.request_timeout_sec,
            ..ReplayOptions::default()
        };
        let api = AgentEnvClient::new(
            &template.runtime,
            &options,
            template.runtime.key().as_deref(),
        )?;
        let metadata = json!({"cassette_job":progress.id.to_string()});
        let timeout = config.sandbox_timeout_sec;
        let create = config
            .templates
            .iter()
            .map(|name| {
                let body = AgentEnvClient::create_body(name, &metadata, timeout);
                Bytes::from(body.to_string())
            })
            .collect();
        let mut trial = Trial {
            config,
            progress,
            api,
            metadata,
            create,
            resume: Bytes::from(json!({"timeout":timeout}).to_string()),
            live: vec![None; config.templates.len()],
            operations: Vec::new(),
            batches: Vec::new(),
        };
        progress.phase("running", "preflight")?;
        let result = trial.measure().await;
        trial.cleanup().await;
        let journal = json!({
            "operations":trial.operations, "batches":trial.batches,
            "remaining":trial.live.into_iter().flatten().collect::<Vec<_>>(),
            "interrupted":progress.stopped()
        });
        progress.lifecycle_report(result, journal)
    }
}

impl Trial<'_> {
    async fn request(&self, phase: Phase, index: usize) -> Result<Option<String>> {
        let id = self.live[index].as_deref().unwrap_or_default();
        match phase {
            Phase::Create => {
                return self
                    .api
                    .launch_once(None, self.create[index].clone())
                    .await
                    .map(Some)
            }
            Phase::Pause => self.api.pause(id).await?,
            Phase::Resume => {
                self.api.launch_once(Some(id), self.resume.clone()).await?;
            }
            Phase::Delete => self.api.delete_once(id).await?,
            Phase::Cleanup => self.api.delete(id).await?,
        }
        Ok(None)
    }

    async fn batch(&mut self, round: usize, phase: Phase, indexes: &[usize]) -> usize {
        let start = Instant::now();
        let trial = &*self;
        let mut calls = FuturesUnordered::new();
        for &index in indexes {
            calls.push(async move {
                let started_at = now();
                let clock = Instant::now();
                let result = trial.request(phase, index).await;
                (index, started_at, clock.elapsed().as_secs_f64(), result)
            });
        }
        // Keep bookkeeping and report serialization outside the batch timer.
        let mut rows = Vec::with_capacity(indexes.len());
        while let Some(row) = calls.next().await {
            rows.push(row);
        }
        drop(calls);
        let wall = start.elapsed().as_secs_f64();
        let mut failed = 0;
        let mut state = self.progress.state.lock().unwrap();
        for (index, started_at, elapsed_sec, result) in rows {
            let mut sandbox_id = self.live[index].clone();
            let mut error = None;
            match result {
                Ok(Some(id)) => {
                    sandbox_id = Some(id);
                    self.live[index] = sandbox_id.clone();
                    state.live(true);
                }
                Ok(None) if matches!(phase, Phase::Delete | Phase::Cleanup) => {
                    self.live[index] = None;
                    state.live(false);
                }
                Ok(None) => {}
                Err(e) => {
                    failed += 1;
                    error = Some(e.to_string());
                }
            }
            self.operations.push(Operation {
                round,
                phase,
                index,
                template: self
                    .config
                    .templates
                    .get(index)
                    .cloned()
                    .unwrap_or_default(),
                sandbox_id,
                started_at,
                elapsed_sec,
                error,
            });
        }
        if round > 0 {
            state.requests(indexes.len(), failed);
        }
        self.batches
            .push(json!({"round":round,"phase":phase,"count":indexes.len(),"wall_sec":wall}));
        failed
    }

    async fn measure(&mut self) -> Result<()> {
        let indexes: Vec<_> = (0..self.config.templates.len()).collect();
        for round in 0..=self.config.rounds {
            // Reuse the client connection after exp observes the second full pool.
            if round == 1 && self.config.wait_for_release {
                self.progress.phase("running", "awaiting_release")?;
                tokio::select! {
                    _ = self.progress.interrupted() => return Ok(()),
                    _ = self.progress.release.notified() => (),
                    _ = tokio::time::sleep(Duration::from_secs(120)) => return Err("lifecycle release timed out".into()),
                }
            }
            let count = if round == 0 {
                indexes.len().min(1)
            } else {
                indexes.len()
            };
            for phase in [Phase::Create, Phase::Pause, Phase::Resume, Phase::Delete] {
                {
                    let mut state = self.progress.state.lock().unwrap();
                    state.repeat = round;
                    state.status["phase"] = json!(phase);
                }
                for batch in indexes[..count].chunks(self.config.batch_size.get()) {
                    if self.progress.stopped() {
                        return Ok(());
                    }
                    if self.batch(round, phase, batch).await > 0 {
                        return Err("lifecycle request failed".into());
                    }
                }
            }
        }
        Ok(())
    }

    async fn cleanup(&mut self) {
        // A create whose response was lost may still have allocated a sandbox.
        if self
            .operations
            .iter()
            .any(|op| op.phase == Phase::Create && op.error.is_some())
        {
            match self.api.matching(&self.metadata).await {
                Ok(ids) => {
                    for id in ids {
                        if !self.live.iter().flatten().any(|known| *known == id) {
                            self.live.push(Some(id));
                        }
                    }
                }
                Err(e) => self
                    .progress
                    .state
                    .lock()
                    .unwrap()
                    .cleanup_errors
                    .push(e.to_string()),
            }
        }
        let remaining: Vec<_> = self
            .live
            .iter()
            .enumerate()
            .filter_map(|(index, id)| id.as_ref().map(|_| index))
            .collect();
        for batch in remaining.chunks(self.config.batch_size.get()) {
            if self.batch(0, Phase::Cleanup, batch).await > 0 {
                self.progress
                    .state
                    .lock()
                    .unwrap()
                    .cleanup_errors
                    .push("sandbox cleanup failed".into());
            }
        }
    }
}

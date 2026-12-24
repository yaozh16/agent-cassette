//! A task owns one sandbox until deletion, including on cancellation.
use super::{
    super::{
        dataset::WorkloadProfile,
        observation::{now, Progress, ReplayTask, ShardMetrics},
        prewarm::TracePrewarmPool,
        storage::Result,
    },
    AgentEnvClient,
};
use serde_json::{json, Value};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

pub(crate) struct TaskExecutor {
    pub api: AgentEnvClient,
    pub replay: super::ReplayOptions,
    pub profile: WorkloadProfile,
    pub pool: TracePrewarmPool<super::prepare::EncodedCommand>,
    pub templates: Vec<String>,
    pub progress: Arc<Progress>,
    pub capacity: Semaphore,
}
impl TaskExecutor {
    async fn steps<'a>(
        &'a self,
        t: &mut ReplayTask,
        trace_index: usize,
        metrics: &ShardMetrics,
        id: &str,
        mut sandbox: Value,
        stop: &mut tokio::sync::watch::Receiver<bool>,
        mut lease: Option<tokio::sync::SemaphorePermit<'a>>,
    ) -> Result<()> {
        let r = &self.replay;
        let p = &self.progress;
        let paused = r.mode == "pause-resume";
        // Pause once after creation and after every completed command.
        let mut cursor = self.pool.open(trace_index);
        loop {
            if paused && !p.stopped() {
                let start = Instant::now();
                let result = self.api.pause(id).await;
                metrics.record(t, "pause", start, None);
                result?;
                lease.take();
            }
            let Some((index, step)) = cursor.next().await? else {
                break;
            };
            let delay = step.delay_sec;
            let start = Instant::now();
            t.requested_delay_sec += delay;
            let wait = async {
                if delay > 0. {
                    tokio::time::sleep(Duration::try_from_secs_f64(delay)?).await
                }
                if paused {
                    lease = Some(self.capacity.acquire().await?)
                }
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
            };
            tokio::select! {biased;_=stop.wait_for(|v| *v)=>return Ok(()),result=wait=>result?}
            t.actual_delay_sec += start.elapsed().as_secs_f64();
            if paused {
                let start = Instant::now();
                let result = self.api.resume(id, r).await;
                metrics.record(t, "resume", start, None);
                sandbox = result?;
            }
            let start = Instant::now();
            let result = self.api.command(&sandbox, r, &step.payload, stop).await;
            let key = match result {
                Ok(Some(0)) => "steps",
                Ok(Some(_)) => "nonzero",
                Ok(None) => "timeouts",
                Err(_) => "errors",
            };
            let stopped = p.stopped();
            metrics.record(t, "command", start, (!stopped).then_some(key));
            if stopped {
                return Ok(());
            }
            t.commands += 1;
            if key != "steps" {
                t.failed_commands += 1;
                t.failures
                    .push(json!({"step":index,"kind":key,"exit_code":result.as_ref().ok()}));
                match result? {
                    None if !r.command_timeout_continue => {
                        return Err(format!("command timeout at step {index}").into())
                    }
                    Some(code) if r.stop_on_error => {
                        return Err(format!("step {index} exited {code}").into())
                    }
                    _ => {}
                }
            }
        }
        t.replay_completed = true;
        Ok(())
    }
    pub async fn task(
        &self,
        index: usize,
        task: usize,
        occurrence: usize,
        repeat: usize,
        metrics: &ShardMetrics,
    ) -> Result<()> {
        let p = &self.progress;
        let start = Instant::now();
        let mut t = ReplayTask {
            task_index: task,
            repeat,
            occurrence,
            trace: self.profile.entries[index].trace.clone(),
            sandbox_template: self.profile.entries[index].sandbox_template.clone(),
            ..ReplayTask::default()
        };
        let metadata = json!({"cassette_job":p.id.to_string(),"cassette_repeat":repeat.to_string(),"cassette_task":task.to_string()});
        p.state.lock().unwrap().visit(index);
        let mut stop = p.stop.subscribe();
        let lease = tokio::select! {biased;_=stop.wait_for(|v| *v)=>return Ok(()),permit=self.capacity.acquire()=>permit?};
        let before = Instant::now();
        let created = self
            .api
            .create(&self.templates[index], &metadata, &self.replay)
            .await;
        metrics.record(&mut t, "create", before, None);
        match created {
            Ok(sandbox) => {
                let id = sandbox["sandboxID"]
                    .as_str()
                    .ok_or("missing sandboxID")?
                    .to_string();
                t.sandbox_create_completed_at = Some(now());
                p.state.lock().unwrap().live(true);
                if !p.stopped() {
                    if let Err(e) = self
                        .steps(&mut t, index, metrics, &id, sandbox, &mut stop, Some(lease))
                        .await
                    {
                        t.error = Some(e.to_string())
                    }
                }
                p.state.lock().unwrap().cleaning += 1;
                let before = Instant::now();
                let mut deleted = self.api.delete(&id).await;
                if deleted.is_err() {
                    deleted = self.api.delete(&id).await
                }
                metrics.record(&mut t, "delete", before, None);
                let mut state = p.state.lock().unwrap();
                state.cleaning -= 1;
                match deleted {
                    Ok(()) => {
                        state.live(false);
                        t.sandbox_deleted_at = Some(now());
                        t.cleanup_succeeded = true;
                    }
                    Err(e) => {
                        state.cleanup_errors.push(format!("delete {id}: {e}"));
                        t.error = Some(e.to_string())
                    }
                }
            }
            Err(e) => {
                t.error = Some(format!("create: {e}"));
                t.cleanup_succeeded = true
            }
        }
        t.truncated = p.stopped();
        t.succeeded = t.replay_completed && t.cleanup_succeeded && !t.truncated;
        t.elapsed_sec = start.elapsed().as_secs_f64();
        p.record(t)
    }
}

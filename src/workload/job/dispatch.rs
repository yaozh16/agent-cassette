//! Run repeats on one environment and always drain sandboxes before stopping it.
use super::{
    super::{
        execution::{AgentEnvClient, CommandPreparer, TaskExecutor},
        observation::{Monitor, Progress},
        prewarm::TracePrewarmPool,
        runtime::Environment,
        storage::{append, Result},
    },
    shard::ShardExecutor,
    Plan,
};
use futures::FutureExt;
use serde_json::Value;
use std::panic::AssertUnwindSafe;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

impl Plan {
    async fn repeats(&self, runner: &Arc<TaskExecutor>, monitor: &mut Monitor) -> Result<()> {
        let t = &self.job.job_template;
        let shards = self.executors(runner);
        let p = &runner.progress;
        let m = &t.measurement;
        let mut clock = tokio::time::interval(Duration::try_from_secs_f64(
            t.observation.sample_interval_sec,
        )?);
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        for repeat in 1..=m.repeats {
            if p.stopped() {
                break;
            }
            p.state
                .lock()
                .unwrap()
                .begin(&self.job.job_template.measurement, repeat);
            p.phase("running", "replaying")?;
            let start = Instant::now();
            let window = Duration::from_secs(m.warmup_sec + m.duration_sec);
            let batch = ShardExecutor::batch(&shards, repeat);
            tokio::pin!(batch);
            let mut sample_error = None;
            loop {
                tokio::select! {
                    result=&mut batch=>{result?;break}
                    _=clock.tick()=>{
                        if let Err(error)=monitor.sample(p,&t.observation,false){
                            sample_error=Some(error);p.stop.send_replace(true);
                        }
                        if !p.stopped() && m.trial_timeout_sec.is_some_and(|limit|start.elapsed().as_secs()>=limit){
                            p.state.lock().unwrap().timed_out=true;p.stop.send_replace(true);
                        }
                    }
                    _=tokio::time::sleep_until((start+window).into()),if self.job.quick()&&!p.stopped()=>{
                        p.stop.send_replace(true);
                    }
                }
            }
            let mut s = p.state.lock().unwrap();
            s.end(&self.job.job_template.measurement, self.job.concurrency);
            if self.job.quick() {
                append(&p.dir.join("observation/windows.jsonl"), &s.window_data())?;
            }
            if let Some(e) = sample_error {
                return Err(e);
            }
            if s.timed_out {
                return Err("measurement timed out".into());
            }
            if s.finish.is_some() || s.status["cancelled"] == true {
                break;
            }
            p.stop.send_replace(false);
        }
        Ok(())
    }
    async fn replay(
        &mut self,
        p: &Arc<Progress>,
        env: &mut Environment,
        monitor: &mut Monitor,
    ) -> Result<()> {
        let t = &self.job.job_template;
        let pool = TracePrewarmPool::prepare(
            &mut self.traces,
            CommandPreparer {
                setup: t.replay.setup_command.as_deref(),
                delay_scale: t.replay.delay_scale,
            },
        )?;
        env.start(&t.runtime, &t.resources)?;
        tokio::select! {_=p.interrupted()=>return Ok(()),ready=env.ready(&t.runtime)=>ready?}
        let api = AgentEnvClient::new(&t.runtime, &t.replay, env.key.as_deref())?;
        let templates = api
            .templates(&t.sandbox, &self.job.workload_profile)
            .await?;
        *monitor = Monitor::open(env.cgroup.clone());
        monitor.sample(p, &t.observation, true)?;
        let runner = Arc::new(TaskExecutor {
            replay: t.replay.clone(),
            profile: self.job.workload_profile.clone(),
            api,
            templates,
            pool,
            progress: p.clone(),
            capacity: Semaphore::new(
                t.scheduling
                    .running_concurrency
                    .unwrap_or(self.job.concurrency),
            ),
        });
        let outcome = self.repeats(&runner, monitor).await;
        let _ = p.phase("cleaning", "sandboxes");
        let cleanup = runner
            .api
            .cleanup(p.id, || p.state.lock().unwrap().live(false))
            .await;
        if let Err(e) = cleanup {
            p.state.lock().unwrap().cleanup_errors.push(e.to_string())
        }
        monitor.sample(p, &t.observation, true)?;
        outcome
    }
    pub async fn execute(mut self, p: &Arc<Progress>) -> Result<()> {
        p.phase("preparing", "starting")?;
        let mut env = loop {
            match Environment::acquire(&self.job.job_template.runtime, p.store.clone(), p.id) {
                Ok(env) => break env,
                Err(e)
                    if e.downcast_ref::<std::io::Error>()
                        .is_some_and(|error| error.kind() == std::io::ErrorKind::WouldBlock) =>
                {
                    tokio::select! {_=p.interrupted()=>return p.complete(Ok(()),Value::Null),_=tokio::time::sleep(Duration::from_secs(1))=>{}}
                }
                Err(e) => return Err(e),
            }
        };
        let mut monitor = Monitor::default();
        let outcome = AssertUnwindSafe(self.replay(p, &mut env, &mut monitor))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err("replay aborted".into()));
        let _ = p.phase("cleaning", "service");
        if let Err(e) = env.stop() {
            p.state.lock().unwrap().cleanup_errors.push(e.to_string())
        }
        p.complete(outcome, monitor.summary)
    }
}

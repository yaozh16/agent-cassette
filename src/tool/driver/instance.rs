//! 调度单个实例，将重叠调用的响应流保留到各自结束。
use super::{
    observe::emit,
    run::{Run, Spec},
};
use crate::{
    common::{helpers::error::Result, telemetry::sink::TelemetrySink},
    tool::{contracts::Execution, protocol::Bindings, trace::Call},
};
use futures::{StreamExt, TryStreamExt};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::Semaphore,
    task::JoinSet,
    time::{sleep_until, Instant},
};
use uuid::Uuid;

pub(super) struct Instance {
    pub id: u32,
    pub run_id: Uuid,
    pub run: Arc<Run>,
    pub sink: Arc<dyn TelemetrySink>,
    pub target: Arc<dyn Execution>,
    pub permits: Arc<Semaphore>,
}

impl Instance {
    pub async fn play(
        self: Arc<Self>,
        spec: Arc<Spec>,
        calls: Arc<Vec<Arc<Call>>>,
        epoch: Instant,
    ) {
        let mut bindings = Bindings::default();
        let mut streams = JoinSet::new();
        for (index, call) in calls.iter().enumerate() {
            let offset = spec
                .fixed_interval_ms
                .map_or(Duration::from_micros(call.start_us), |ms| {
                    Duration::from_millis(u64::from(ms) * index as u64)
                });
            let due = epoch + offset;
            sleep_until(due).await;
            let permit = self
                .permits
                .clone()
                .acquire_owned()
                .await
                .expect("instance owns semaphore");
            let start = Instant::now();
            let late = (start - due).as_micros() as u64;
            self.run.started(late);
            self.event(
                call,
                "dispatch",
                json!({"scheduled_us":offset.as_micros() as u64,"late_us":late}),
            );
            let opened: Result<_> = async {
                let request = bindings.request(call)?;
                let mut response = self.target.execute(&request).await?;
                self.event(
                    call, "headers",
                    json!({"status": response.status, "elapsed_us": start.elapsed().as_micros() as u64}),
                );
                let instance = self.clone();
                let observed = call.clone();
                let mut first = true;
                if response.headers.get("content-type").is_some_and(|ct| ct.contains("connect+")) {
                    response.stream = crate::tool::protocol::observe_errors(response.stream);
                }
                response.stream = response.stream.inspect_ok(move |_| {
                    if first {
                        let elapsed = start.elapsed().as_micros() as u64;
                        instance.event(&observed, "first_chunk", json!({"elapsed_us": elapsed}));
                        first = false;
                    }
                }).boxed();
                bindings.bind(call,&mut response).await?;
                Ok(response)
            }.await;
            let (instance, current) = (self.clone(), call.clone());
            let finish = async move {
                let _permit = permit;
                let result: Result<bool> = async {
                    let mut response = opened?;
                    while response.stream.try_next().await?.is_some() {}
                    Ok(response.status < 400)
                }
                .await;
                let duration = start.elapsed().as_micros() as u64;
                let success = matches!(result, Ok(true));
                instance.event(&current,"end",json!({"elapsed_us":duration,"success":success,"error":result.err().map(|e|e.to_string())}));
                instance.run.finished(duration, success);
            };
            if calls
                .get(index + 1)
                .is_some_and(|next| next.start_us < call.start_us.saturating_add(call.end_us))
            {
                streams.spawn(finish);
            } else {
                finish.await;
            }
            while streams.try_join_next().is_some() {}
        }
        while streams.join_next().await.is_some() {}
    }

    fn event(&self, call: &Call, kind: &str, detail: serde_json::Value) {
        emit(
            self.sink.as_ref(),
            self.run_id,
            self.id,
            call.sequence,
            kind,
            detail,
        );
    }
}

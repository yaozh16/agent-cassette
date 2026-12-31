//! 会话绑定、trace 所有权与运行管理。
use super::super::{
    contracts::{Events, Execution, Request, Response},
    driver::{self, Runs},
    record::Recording,
    replay::Responder,
    trace::{Manifest, Store},
};
use crate::common::helpers::error::{Error, Result};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use uuid::Uuid;
#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Spec {
    Forward,
    Record,
    Replay {
        trace_id: Uuid,
        event_interval_ms: Option<u32>,
    },
}
enum Session {
    Forward,
    Record(Arc<Recording>),
    Replay(Responder),
}
pub(super) struct Service {
    store: Store,
    execution: Vec<Arc<dyn Execution>>,
    runs: Runs,
    sessions: Mutex<HashMap<Uuid, Arc<Session>>>,
    telemetry: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
}
impl Service {
    pub fn new(
        store: Store,
        execution: Vec<Arc<dyn Execution>>,
        telemetry: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
    ) -> Self {
        Self {
            store,
            execution,
            runs: Runs::default(),
            sessions: Mutex::default(),
            telemetry,
        }
    }
    pub async fn metadata(&self, id: Uuid) -> Result<Manifest> {
        self.store.metadata(id).await
    }
    pub async fn run(&self, spec: driver::Spec) -> Result<Uuid> {
        let calls = self.store.open(spec.trace_id).await?;
        self.runs
            .start(spec, calls, self.execution.clone(), self.telemetry.clone())
    }
    pub fn status(&self, id: Uuid, cancel: bool) -> Result<driver::Status> {
        self.runs.status(id, cancel)
    }
    pub async fn open(&self, spec: Spec) -> Result<Uuid> {
        let id = Uuid::new_v4();
        if !matches!(spec, Spec::Replay { .. }) {
            self.target()?;
        }
        let events = |container| Events {
            sink: self.telemetry.clone(),
            session: id,
            container,
        };
        let session = match spec {
            Spec::Forward => Session::Forward,
            Spec::Record => Session::Record(
                Recording::new(id, self.store.clone(), events("tool/record")).await?,
            ),
            Spec::Replay {
                trace_id,
                event_interval_ms,
            } => Session::Replay(Responder::new(
                self.store.open(trace_id).await?,
                events("tool/replay"),
                event_interval_ms.map(|ms| Duration::from_millis(ms.into())),
            )),
        };
        self.sessions.lock().unwrap().insert(id, Arc::new(session));
        Ok(id)
    }
    fn target(&self) -> Result<&dyn Execution> {
        self.execution.first().map(Arc::as_ref).ok_or_else(|| {
            Error::Invalid("configure tool.protocol.targets for real execution".into())
        })
    }
    fn session(&self, id: Uuid) -> Result<Arc<Session>> {
        self.sessions
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::NotFound("tool session".into()))
    }
    pub async fn close(&self, id: Uuid) -> Result<()> {
        let session = self.session(id)?;
        if let Session::Record(r) = session.as_ref() {
            r.seal().await?;
        }
        self.sessions.lock().unwrap().remove(&id);
        Ok(())
    }
    pub async fn call(&self, id: Uuid, req: Request) -> Result<Response> {
        match self.session(id)?.as_ref() {
            Session::Forward => self.target()?.execute(&req).await,
            Session::Record(r) => r.call(self.target()?, req).await,
            Session::Replay(r) => r.call(req).await,
        }
    }
}

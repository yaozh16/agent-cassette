//! 将会话内的录制和回放事件关联到同一个 trace 调用序号。
use crate::common::{
    contracts::telemetry::event::TelemetryEvent,
    helpers::time::{Clock, SystemClock},
    telemetry::sink::TelemetrySink,
};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub(crate) struct Events {
    pub sink: Arc<dyn TelemetrySink>,
    pub session: Uuid,
    pub container: &'static str,
}

impl Events {
    pub fn emit(&self, seq: Option<u64>, kind: &str, detail: Value) {
        self.sink.emit(TelemetryEvent {
            ts_us: SystemClock.now_us(),
            session_id: self.session.to_string(),
            request_id: seq.map(|value| value.to_string()).unwrap_or_default(),
            container: self.container.to_owned(),
            kind: kind.to_owned(),
            detail,
            group: "default".into(),
        });
    }
}

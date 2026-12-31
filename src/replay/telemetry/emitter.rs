use std::sync::Arc;

use crate::common::contracts::telemetry::event::TelemetryEvent;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::common::telemetry::sink::TelemetrySink;

#[derive(Clone)]
pub struct ReplayTelemetry {
    sink: Arc<dyn TelemetrySink>,
    clock: SystemClock,
}

impl ReplayTelemetry {
    pub fn new(sink: Arc<dyn TelemetrySink>) -> Self {
        Self {
            sink,
            clock: SystemClock,
        }
    }

    pub fn emit(
        &self,
        kind: &str,
        group: &str,
        session_id: &str,
        request_id: &str,
        detail: serde_json::Value,
    ) {
        self.sink.emit(TelemetryEvent {
            ts_us: self.clock.now_us(),
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
            container: "replay".to_string(),
            kind: kind.to_string(),
            detail,
            group: group.to_string(),
        });
    }
}

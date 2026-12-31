use crate::common::{
    contracts::telemetry::event::TelemetryEvent,
    helpers::time::{Clock, SystemClock},
    telemetry::sink::TelemetrySink,
};
use serde_json::Value;
use uuid::Uuid;

pub(super) fn emit(
    sink: &dyn TelemetrySink,
    id: Uuid,
    instance: u32,
    sequence: u64,
    kind: &str,
    detail: Value,
) {
    sink.emit(TelemetryEvent {
        ts_us: SystemClock.now_us(),
        container: "tool/driver".into(),
        kind: kind.into(),
        session_id: id.to_string(),
        request_id: format!("{instance}/{sequence}"),
        group: "default".into(),
        detail,
    });
}

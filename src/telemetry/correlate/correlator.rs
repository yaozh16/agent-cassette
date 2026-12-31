use crate::common::contracts::telemetry::event::TelemetryEvent;

/// 事件已携带 session/request 关联 ID，此步为一致性校验与补齐（单实例恒等）。
pub struct Correlator;

impl Correlator {
    pub fn correlate(&self, ev: TelemetryEvent) -> TelemetryEvent {
        ev
    }
}

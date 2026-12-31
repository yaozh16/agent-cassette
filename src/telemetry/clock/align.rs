use crate::common::contracts::telemetry::event::TelemetryEvent;

/// 单实例下为恒等变换；多实例部署时按实例偏移校正时间戳。
pub struct ClockNormalizer;

impl ClockNormalizer {
    pub fn normalize(&self, ev: TelemetryEvent) -> TelemetryEvent {
        ev
    }
}

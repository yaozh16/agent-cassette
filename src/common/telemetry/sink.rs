use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::mpsc;

use crate::common::contracts::telemetry::event::TelemetryEvent;

pub trait TelemetrySink: Send + Sync {
    fn emit(&self, event: TelemetryEvent);
}

pub struct ChannelSink {
    tx: mpsc::Sender<TelemetryEvent>,
    dropped: Arc<AtomicU64>,
}

impl TelemetrySink for ChannelSink {
    fn emit(&self, event: TelemetryEvent) {
        // 有界通道满时丢弃并计数（避免无界积压），由 telemetry 容器可查。
        if self.tx.try_send(event).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// 由 telemetry 容器的 ingest 通道创建打点传输。
pub fn channel_sink(
    tx: mpsc::Sender<TelemetryEvent>,
    dropped: Arc<AtomicU64>,
) -> Arc<dyn TelemetrySink> {
    Arc::new(ChannelSink { tx, dropped })
}

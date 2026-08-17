use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::common::contracts::telemetry::event::TelemetryEvent;
use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::{channel_sink, TelemetrySink};

use super::super::buffer::Buffer;
use super::super::clock::ClockNormalizer;
use super::super::config::TelemetryConfig;
use super::super::correlate::Correlator;
use super::super::export::Exporter;

pub struct Ingestor {
    tx: mpsc::Sender<TelemetryEvent>,
    dropped: Arc<AtomicU64>,
    buffer: Arc<Buffer>,
    exporter: Arc<dyn Exporter>,
    clock: ClockNormalizer,
    correlator: Correlator,
    flush_interval: Duration,
    flush_threshold: usize,
    recent: Arc<Mutex<VecDeque<TelemetryEvent>>>,
}

const RECENT_CAPACITY: usize = 1024;

impl Ingestor {
    pub fn start(cfg: &TelemetryConfig, exporter: Arc<dyn Exporter>) -> Result<Arc<Self>> {
        let capacity = (cfg.buffer_capacity * 4).max(1024);
        let (tx, rx) = mpsc::channel(capacity);
        let ingestor = Arc::new(Self {
            tx,
            dropped: Arc::new(AtomicU64::new(0)),
            buffer: Arc::new(Buffer::new(cfg.buffer_capacity)),
            exporter,
            clock: ClockNormalizer,
            correlator: Correlator,
            flush_interval: Duration::from_millis(cfg.flush_interval_ms),
            flush_threshold: cfg.buffer_capacity.min(256),
            recent: Arc::new(Mutex::new(VecDeque::new())),
        });
        let worker = Arc::clone(&ingestor);
        tokio::spawn(async move {
            worker.run(rx).await;
        });
        Ok(ingestor)
    }

    /// 供各容器使用的打点传输。
    pub fn sink(&self) -> Arc<dyn TelemetrySink> {
        channel_sink(self.tx.clone(), Arc::clone(&self.dropped))
    }

    /// 因通道打满被丢弃的事件数（高压下的数据面损失可观测）。
    pub fn dropped_events(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// 最近事件快照（供控制面查询，容量上限 RECENT_CAPACITY）。
    pub fn recent_events(&self, limit: usize) -> Vec<TelemetryEvent> {
        let limit = limit.min(RECENT_CAPACITY);
        self.recent
            .lock()
            .map(|q| q.iter().rev().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    async fn run(&self, mut rx: mpsc::Receiver<TelemetryEvent>) {
        let mut tick = tokio::time::interval(self.flush_interval);
        loop {
            tokio::select! {
                ev = rx.recv() => {
                    match ev {
                        Some(ev) => {
                            let ev = self.correlator.correlate(self.clock.normalize(ev));
                            self.buffer.push(ev.clone());
                            if let Ok(mut recent) = self.recent.lock() {
                                if recent.len() >= RECENT_CAPACITY {
                                    recent.pop_front();
                                }
                                recent.push_back(ev);
                            }
                            if self.buffer.len() >= self.flush_threshold {
                                self.flush().await;
                            }
                        }
                        None => {
                            self.flush().await;
                            break;
                        }
                    }
                }
                _ = tick.tick() => {
                    self.flush().await;
                }
            }
        }
    }

    /// 批量落盘：同步文件 IO 放入 spawn_blocking，避免阻塞 tokio worker。
    async fn flush(&self) {
        let batch = self.buffer.drain();
        if batch.is_empty() {
            return;
        }
        let exporter = Arc::clone(&self.exporter);
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(err) = exporter.export(&batch) {
                tracing::warn!("telemetry export failed: {err}");
            }
        })
        .await;
    }
}

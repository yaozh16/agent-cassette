use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::common::contracts::telemetry::event::TelemetryEvent;

pub struct Buffer {
    capacity: usize,
    queue: Arc<Mutex<VecDeque<TelemetryEvent>>>,
}

impl Buffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            queue: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub fn push(&self, ev: TelemetryEvent) {
        if let Ok(mut q) = self.queue.lock() {
            if q.len() >= self.capacity {
                q.pop_front();
            }
            q.push_back(ev);
        }
    }

    pub fn len(&self) -> usize {
        self.queue.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn drain(&self) -> Vec<TelemetryEvent> {
        self.queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

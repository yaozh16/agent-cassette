use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::common::contracts::telemetry::event::TelemetryEvent;

/// 最近事件快照容量（供控制面查询）。
const RECENT_CAPACITY: usize = 1024;

struct BufferState {
    queue: VecDeque<TelemetryEvent>,
    recent: VecDeque<TelemetryEvent>,
}

pub struct Buffer {
    capacity: usize,
    state: Arc<Mutex<BufferState>>,
}

impl Buffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            state: Arc::new(Mutex::new(BufferState {
                queue: VecDeque::new(),
                recent: VecDeque::new(),
            })),
        }
    }

    pub fn push(&self, ev: TelemetryEvent) {
        if let Ok(mut state) = self.state.lock() {
            if state.queue.len() >= self.capacity {
                state.queue.pop_front();
            }
            state.queue.push_back(ev.clone());
            if state.recent.len() >= RECENT_CAPACITY {
                state.recent.pop_front();
            }
            state.recent.push_back(ev);
        }
    }

    pub fn len(&self) -> usize {
        self.state.lock().map(|s| s.queue.len()).unwrap_or(0)
    }

    pub fn drain(&self) -> Vec<TelemetryEvent> {
        self.state
            .lock()
            .map(|mut s| s.queue.drain(..).collect())
            .unwrap_or_default()
    }

    /// 最近事件快照（新→旧），供控制面查询。
    pub fn recent_snapshot(&self, limit: usize) -> Vec<TelemetryEvent> {
        let limit = limit.min(RECENT_CAPACITY);
        self.state
            .lock()
            .map(|s| s.recent.iter().rev().take(limit).cloned().collect())
            .unwrap_or_default()
    }
}

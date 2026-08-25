use std::fmt::Write;

#[derive(Debug, Clone)]
pub struct SseEvent {
    pub data: String,
    pub event: Option<String>,
    pub observed_at_us: Option<u64>,
}

impl SseEvent {
    pub fn data(data: impl Into<String>) -> Self {
        Self {
            data: data.into(),
            event: None,
            observed_at_us: None,
        }
    }

    pub fn with_event(mut self, event: impl Into<String>) -> Self {
        self.event = Some(event.into());
        self
    }

    pub fn observed_at(mut self, observed_at_us: u64) -> Self {
        self.observed_at_us = Some(observed_at_us);
        self
    }

    /// 序列化为 SSE 线协议（每行 `data: ...`，事件结束以空行分隔）。
    pub fn to_wire(&self) -> String {
        let mut out = String::new();
        if let Some(event) = &self.event {
            let _ = writeln!(out, "event: {event}");
        }
        for line in self.data.lines() {
            let _ = writeln!(out, "data: {line}");
        }
        out.push('\n');
        out
    }
}

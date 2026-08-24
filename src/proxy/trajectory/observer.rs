use crate::common::contracts::protocol::LlmRequest;
use crate::common::contracts::request::NormalizedRequest;
use crate::recorder::session::ChunkRecord;

/// 单次转发的轨迹收集器（逐 chunk 记录时间戳）。
pub struct TrajectoryObserver {
    session_id: String,
    provider: String,
    model: String,
    request: NormalizedRequest,
    request_raw: Option<LlmRequest>,
    started_ms: u64,
    chunks: Vec<ChunkRecord>,
    finish_reason: Option<String>,
}

impl TrajectoryObserver {
    pub fn new(
        session_id: &str,
        provider: &str,
        model: &str,
        raw_body: &serde_json::Value,
        started_ms: u64,
    ) -> Self {
        let req: LlmRequest = serde_json::from_value(raw_body.clone()).unwrap_or_default();
        Self {
            session_id: session_id.to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            request: NormalizedRequest::from(&req),
            request_raw: Some(req),
            started_ms,
            chunks: Vec::new(),
            finish_reason: None,
        }
    }

    pub fn record(&mut self, chunk: ChunkRecord, now_ms: u64) {
        let mut chunk = chunk;
        chunk.ts_ms = now_ms.saturating_sub(self.started_ms) as u32;
        if !chunk.delta.is_empty() || !chunk.tool_calls.is_empty() {
            self.chunks.push(chunk);
        }
    }

    pub fn finish(mut self) -> Trajectory {
        let ttft_ms = self.chunks.first().map(|c| c.ts_ms).unwrap_or(0);
        let tpot_ms = if self.chunks.len() > 1 {
            Some(
                (self.chunks.last().map(|c| c.ts_ms).unwrap_or(0)
                    - self.chunks.first().map(|c| c.ts_ms).unwrap_or(0)) as u32
                    / (self.chunks.len() as u32 - 1),
            )
        } else {
            None
        };
        self.finish_reason = self.chunks.last().and_then(|c| {
            if !c.tool_calls.is_empty() {
                Some("tool_calls".to_string())
            } else {
                None
            }
        });
        Trajectory {
            session_id: self.session_id,
            group: String::new(),
            provider: self.provider,
            model: self.model,
            request: self.request,
            request_raw: self.request_raw,
            chunks: self.chunks,
            ttft_ms,
            tpot_ms,
            finish_reason: self.finish_reason,
            hook_operation: None,
        }
    }
}

pub type Trajectory = crate::recorder::session::Trajectory;

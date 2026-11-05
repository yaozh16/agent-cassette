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
    started_us: u64,
    /// 上游流结束时刻（用于总耗时）；未收到流结束信号时为 `None`。
    stream_end_us: Option<u64>,
    chunks: Vec<ChunkRecord>,
    first_output_us: Option<u64>,
    last_output_us: Option<u64>,
    prompt_tokens: Option<u32>,
    cached_tokens: Option<u32>,
    output_tokens: Option<u32>,
    finish_reason: Option<String>,
}

impl TrajectoryObserver {
    pub fn new(
        session_id: &str,
        provider: &str,
        model: &str,
        raw_body: &serde_json::Value,
        started_us: u64,
    ) -> Self {
        let req: LlmRequest = serde_json::from_value(raw_body.clone()).unwrap_or_default();
        Self {
            session_id: session_id.to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            request: NormalizedRequest::from(&req),
            request_raw: Some(req),
            started_us,
            stream_end_us: None,
            chunks: Vec::new(),
            first_output_us: None,
            last_output_us: None,
            prompt_tokens: None,
            cached_tokens: None,
            output_tokens: None,
            finish_reason: None,
        }
    }

    pub fn record(&mut self, chunk: ChunkRecord, now_us: u64) {
        let mut chunk = chunk;
        chunk.ts_ms = (now_us.saturating_sub(self.started_us) / 1000) as u32;
        if !chunk.delta.is_empty() || !chunk.tool_calls.is_empty() || chunk.raw.is_some() {
            self.chunks.push(chunk);
        }
    }

    pub fn observe_output(&mut self, now_us: u64) {
        self.first_output_us.get_or_insert(now_us);
        self.last_output_us = Some(now_us);
    }

    /// 标记上游流结束时刻，用于计算总耗时（wall time）。
    pub fn mark_stream_end(&mut self, now_us: u64) {
        self.stream_end_us = Some(now_us);
    }

    /// 记录上游响应的 usage：prompt/缓存命中/输出 token。
    pub fn record_usage(&mut self, usage: &crate::common::contracts::protocol::LlmUsage) {
        self.prompt_tokens = Some(usage.prompt_tokens);
        self.cached_tokens = usage
            .prompt_tokens_details
            .as_ref()
            .map(|details| details.cached_tokens);
        self.output_tokens = Some(usage.completion_tokens);
    }

    pub fn finish(mut self) -> Trajectory {
        let ttft_ms = self.chunks.first().map(|c| c.ts_ms).unwrap_or(0);
        let output_duration_us = self
            .first_output_us
            .zip(self.last_output_us)
            .map(|(first, last)| last.saturating_sub(first));
        // 总耗时按 wall time 计：请求发出到上游流结束。
        let total_duration_us = self
            .stream_end_us
            .map(|end| end.saturating_sub(self.started_us));
        let tpot_ms = self.output_tokens.and_then(|tokens| {
            output_duration_us
                .filter(|duration| tokens > 1 && *duration > 0)
                .map(|duration| duration as f64 / (tokens - 1) as f64 / 1000.0)
        });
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
            prompt_tokens: self.prompt_tokens,
            cached_tokens: self.cached_tokens,
            output_tokens: self.output_tokens,
            output_duration_us,
            total_duration_us,
            started_at_us: Some(self.started_us),
            finish_reason: self.finish_reason,
            hook_operation: None,
        }
    }
}

pub type Trajectory = crate::recorder::session::Trajectory;

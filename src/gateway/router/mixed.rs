use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use futures::StreamExt;
use tokio::time::Duration;

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::{Error, Result};
use crate::control::runtime::policy::RuntimePolicy;
use crate::replay::rng::SeededRng;

use super::mode::{BackendContext, BackendStream, LlmBackend};

/// 混合整形：真实转发 + 注入延迟整形与扰动（UC-08 混合档）。
pub struct MixedBackend {
    inner: Arc<dyn LlmBackend>,
    policy: Arc<RwLock<RuntimePolicy>>,
}

impl MixedBackend {
    pub fn new(inner: Arc<dyn LlmBackend>, policy: Arc<RwLock<RuntimePolicy>>) -> Self {
        Self { inner, policy }
    }
}

#[async_trait]
impl LlmBackend for MixedBackend {
    async fn stream(
        &self,
        ctx: BackendContext,
        req: crate::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        let policy = self
            .policy
            .read()
            .map(|p| p.clone())
            .map_err(|_| Error::Internal("policy lock poisoned".into()))?;
        let ttft_override = ctx.shape.ttft_ms;
        let tpot_override = ctx.shape.tpot_ms;
        let inner_stream = self.inner.stream(ctx, req, raw).await?;
        let ttft_ms = ttft_override.unwrap_or(policy.shaping.direct.ttft_ms) as u64;
        let tpot_ms = tpot_override.unwrap_or(policy.shaping.direct.tpot_ms) as u64;
        let heavy_tail_ms = policy.fault.heavy_tail_ms as u64;
        let heavy_tail_prob = policy.fault.heavy_tail_prob;
        let seed = policy.seed;

        let events = retimed_stream(
            inner_stream.events,
            ttft_ms,
            tpot_ms,
            heavy_tail_ms,
            heavy_tail_prob,
            seed,
        );
        Ok(BackendStream {
            events: Box::pin(events),
        })
    }
}

fn retimed_stream(
    inner: super::mode::BoxStream<Result<SseEvent>>,
    ttft_ms: u64,
    tpot_ms: u64,
    heavy_tail_ms: u64,
    heavy_tail_prob: f64,
    seed: u64,
) -> impl futures::Stream<Item = Result<SseEvent>> + Send {
    futures::stream::unfold(
        (
            inner,
            true,
            SeededRng::new(seed),
            ttft_ms,
            tpot_ms,
            heavy_tail_ms,
            heavy_tail_prob,
        ),
        |(mut inner, mut first, mut rng, ttft_ms, tpot_ms, heavy_tail_ms, heavy_tail_prob)| async move {
            let item = inner.next().await?;
            match item {
                Ok(sse) => {
                    let is_done = sse.data.trim() == "[DONE]";
                    if !is_done {
                        let mut delay = if first {
                            first = false;
                            ttft_ms
                        } else {
                            tpot_ms
                        };
                        if heavy_tail_ms > 0
                            && heavy_tail_prob > 0.0
                            && rng.next_f64() < heavy_tail_prob
                        {
                            delay = delay.saturating_add(heavy_tail_ms);
                        }
                        tokio::time::sleep(Duration::from_millis(delay)).await;
                    }
                    Some((
                        Ok(sse),
                        (
                            inner,
                            first,
                            rng,
                            ttft_ms,
                            tpot_ms,
                            heavy_tail_ms,
                            heavy_tail_prob,
                        ),
                    ))
                }
                Err(e) => Some((
                    Err(e),
                    (
                        inner,
                        first,
                        rng,
                        ttft_ms,
                        tpot_ms,
                        heavy_tail_ms,
                        heavy_tail_prob,
                    ),
                )),
            }
        },
    )
}

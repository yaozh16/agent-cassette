//! 探针转发实现：复用 Provider 适配器透明转发已裁剪 body，仅计时、不录制。

use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use tokio::sync::watch;

use crate::common::helpers::error::Result;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::replay::probe::{ProbeClient, ProbeConfig, ProbeHandle};

use super::super::provider::create_adapter;
use super::ForwardRouter;

#[async_trait]
impl ProbeClient for ForwardRouter {
    async fn probe(
        &self,
        _session_id: &str,
        _request_id: &str,
        _group: &str,
        body: serde_json::Value,
        spec: &ProbeConfig,
    ) -> Result<ProbeHandle> {
        let requested_model = body.get("model").and_then(serde_json::Value::as_str);
        let upstream = self.upstreams.resolve_model(requested_model).await?;
        let adapter = create_adapter(&upstream);
        let mut body_for_provider = body;
        body_for_provider["model"] = serde_json::Value::String(upstream.model);
        let sent_us = SystemClock.now_us();
        let (first_tx, first_rx) = watch::channel(None);
        let (end_tx, end_rx) = watch::channel(None);
        let provider_stream = adapter.stream_chat(body_for_provider).await?;
        let timeout_ms = spec.timeout_ms;
        tokio::spawn(async move {
            let mut stream = provider_stream.events;
            let mut first_seen = false;
            let deadline = tokio::time::sleep(Duration::from_millis(timeout_ms));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    ev = stream.next() => match ev {
                        Some(Ok(_sse)) => {
                            if !first_seen {
                                first_seen = true;
                                let _ = first_tx.send(Some(SystemClock.now_us()));
                            }
                        }
                        Some(Err(_e)) => break,
                        None => break,
                    },
                    _ = &mut deadline => break,
                }
            }
            let _ = end_tx.send(Some(SystemClock.now_us()));
        });
        Ok(ProbeHandle {
            sent_us,
            first_byte: first_rx,
            stream_end: end_rx,
        })
    }
}

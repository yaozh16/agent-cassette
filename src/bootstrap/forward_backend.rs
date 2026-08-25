use std::sync::Arc;

use async_trait::async_trait;

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::error::Result;
use crate::gateway::router::{BackendContext, BackendStream, LlmBackend};
use crate::proxy::Proxy;

pub(super) struct ForwardBackend {
    pub proxy: Arc<Proxy>,
}

#[async_trait]
impl LlmBackend for ForwardBackend {
    async fn stream(
        &self,
        context: BackendContext,
        _request: LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        let stream = self
            .proxy
            .router()
            .forward(
                &context.session_id,
                &context.request_id,
                &context.group,
                context.force_recording,
                raw,
            )
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}

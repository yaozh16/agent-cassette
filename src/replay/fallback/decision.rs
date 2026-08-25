//! miss 决策：按 on_miss 策略回退真实转发或保持原错误（含 replay.fallback 打点）。

use std::sync::Arc;

use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::error::{Error, Result};
use crate::gateway::router::{BackendContext, BackendStream, LlmBackend};
use crate::replay::telemetry::ReplayTelemetry;

use super::config::FallbackOnMiss;

/// 剧本数据不可用时的统一出口：
/// - `on_miss=forward` 且已注入转发后端：打点并委托真实转发（原样转发，不裁剪 / 不探针 / 不计数）；
/// - 否则保持原错误语义（no_match → NotFound 502；选中候选后的 load_error → 原仓库错误）。
pub async fn decide(
    fallback: Option<Arc<dyn LlmBackend>>,
    on_miss: FallbackOnMiss,
    reason: &str,
    script_id: Option<&str>,
    error: Option<Error>,
    ctx: BackendContext,
    req: LlmRequest,
    raw: serde_json::Value,
    telemetry: &ReplayTelemetry,
) -> Result<BackendStream> {
    if on_miss == FallbackOnMiss::Forward {
        if let Some(backend) = fallback {
            telemetry.emit(
                "replay.fallback",
                &ctx.group,
                &ctx.session_id,
                &ctx.request_id,
                serde_json::json!({
                    "reason": reason,
                    "script": script_id,
                    "error": error.as_ref().map(|e| e.to_string()),
                }),
            );
            return backend.stream(ctx, req, raw).await;
        }
    }
    match error {
        Some(e) => Err(e),
        None => Err(Error::NotFound("no script node matched".into())),
    }
}

use crate::common::contracts::script::node::{MatchKey, StructuredKey};
use crate::common::contracts::script::response_data::{RecordedChunk, RecordedResponseData};
use crate::common::contracts::script::{RequestHookMapping, Script, ScriptMeta, ScriptNode};
use crate::common::helpers::error::Result;
use crate::common::helpers::time::{Clock, SystemClock};

use super::super::session::Trajectory;

/// 将录制轨迹转换为结构化剧本（单个节点，请求内容作为匹配键）。
pub struct ScriptBuilder {
    clock: SystemClock,
}

impl ScriptBuilder {
    pub fn new() -> Self {
        Self { clock: SystemClock }
    }

    pub fn build(&self, traj: &Trajectory) -> Result<Script> {
        let content_sig = traj.request.content_sig.trim().to_string();
        let match_key = if content_sig.is_empty() {
            MatchKey::Structured(StructuredKey {
                model: Some(traj.model.clone()),
                first_role: traj.request.role_seq.first().cloned(),
                prefix: None,
            })
        } else {
            MatchKey::Prefix(content_sig)
        };

        let chunks = traj
            .chunks
            .iter()
            .map(|c| RecordedChunk {
                delta: c.delta.clone(),
                ts_ms: c.ts_ms,
                tool_calls: c.tool_calls.clone(),
                raw: c.raw.clone(),
            })
            .collect();

        let script_id = if traj.session_id.is_empty() {
            format!("script-{}", self.clock.now_us())
        } else {
            traj.session_id.clone()
        };

        Ok(Script {
            meta: ScriptMeta {
                id: script_id,
                name: format!("{} {}", traj.provider, traj.model),
                version: 0,
                created_at_us: self.clock.now_us(),
                node_count: 1,
                source_session: Some(traj.session_id.clone()),
                provider: Some(traj.provider.clone()),
                model: Some(traj.model.clone()),
                tags: Vec::new(),
            },
            nodes: vec![ScriptNode {
                match_key,
                response: RecordedResponseData {
                    chunks,
                    ttft_ms: traj.ttft_ms,
                    tpot_ms: traj.tpot_ms,
                    prompt_tokens: traj.prompt_tokens,
                    cached_tokens: traj.cached_tokens,
                    output_tokens: traj.output_tokens,
                    output_duration_us: traj.output_duration_us,
                    finish_reason: traj.finish_reason.clone(),
                    started_at_us: traj.started_at_us,
                    total_duration_us: traj.total_duration_us,
                },
                hook: traj.hook_operation.clone().map(RequestHookMapping),
                weight: 1.0,
            }],
            request_raw: traj.request_raw.clone(),
        })
    }
}

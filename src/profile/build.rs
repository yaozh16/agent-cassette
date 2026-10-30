//! 画像装配入口：磁带 + 录/放两侧 sidecar → SessionProfile。

use crate::common::contracts::profile::ReplayDim;
use crate::common::contracts::profile::SessionProfile;
use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::script::Script;

use super::llm::build_llm_profile;
use super::session::build_session_stats;
use super::timeline::{build_attribution, build_timeline};
use super::tool::build_tool_dim;

/// 构建完整会话画像。`tool` 为录制侧 sidecar；`replay_tool` 为回放侧
/// sidecar（存在时并入 `replay` 维度供前端双带对比）。
pub fn build_profile(
    script: &Script,
    tool: Option<&ToolSidecar>,
    replay_tool: Option<&ToolSidecar>,
) -> SessionProfile {
    let llm = build_llm_profile(script);
    let tool_dim = tool.map(build_tool_dim);
    let timeline = build_timeline(script, tool);
    let replay = replay_tool.map(|sidecar| ReplayDim {
        tool: Some(build_tool_dim(sidecar)),
        timeline: build_timeline(script, Some(sidecar)),
    });
    let session = build_session_stats(&llm.rounds, tool);
    SessionProfile {
        session_id: script.meta.id.clone(),
        llm,
        tool: tool_dim,
        timeline: timeline.clone(),
        replay,
        session,
        attribution: timeline.as_ref().map(build_attribution),
    }
}

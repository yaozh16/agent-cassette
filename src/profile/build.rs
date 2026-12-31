//! 画像装配入口：磁带 + 行为 sidecar → SessionProfile。

use crate::common::contracts::profile::SessionProfile;
use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::script::Script;

use super::llm::build_llm_profile;
use super::session::build_session_stats;
use super::timeline::{build_attribution, build_timeline};
use super::tool::build_tool_dim;

/// 构建会话行为画像。`tool` 为磁带的 AcTrail 行为 sidecar。
pub fn build_profile(script: &Script, tool: Option<&ToolSidecar>) -> SessionProfile {
    let llm = build_llm_profile(script);
    let tool_dim = tool.map(build_tool_dim);
    let timeline = build_timeline(script, tool);
    let session = build_session_stats(&llm.rounds, tool);
    let attribution = timeline.as_ref().map(build_attribution);
    SessionProfile {
        session_id: script.meta.id.clone(),
        llm,
        tool: tool_dim,
        timeline,
        session,
        attribution,
    }
}

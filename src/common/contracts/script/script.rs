use serde::{Deserialize, Serialize};

use crate::common::contracts::protocol::LlmRequest;

use super::node::ScriptNode;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptMeta {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub created_at_us: u64,
    /// 剧本节点数（就地追加/更新时变化，供列表展示与指纹使用）。
    #[serde(default)]
    pub node_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    pub meta: ScriptMeta,
    pub nodes: Vec<ScriptNode>,
    /// 触发该剧本录制的首个原始 LLM 请求；旧版字段在读取时保留，供外部采集链路消费。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_raw: Option<LlmRequest>,
}

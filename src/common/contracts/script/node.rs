use serde::{Deserialize, Serialize};

use super::hook_mapping::RequestHookMapping;
use super::response_data::RecordedResponseData;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptNode {
    pub match_key: MatchKey,
    pub response: RecordedResponseData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<RequestHookMapping>,
    #[serde(default = "default_weight")]
    pub weight: f32,
}

fn default_weight() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum MatchKey {
    Exact(String),
    Prefix(String),
    Structured(StructuredKey),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct StructuredKey {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
}

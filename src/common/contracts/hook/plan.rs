use serde::{Deserialize, Serialize};

use super::HookOperation;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelativeHookOperation {
    pub next_n_steps: u64,
    pub operation: HookOperation,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookPlanDraft {
    #[serde(default)]
    pub entries: Vec<RelativeHookOperation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledHookOperation {
    pub target_step: u64,
    pub operation: HookOperation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookPlan {
    pub screenplay_id: String,
    pub current_step: u64,
    #[serde(default)]
    pub entries: Vec<ScheduledHookOperation>,
}

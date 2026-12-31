use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AgentRecord {
    pub format_version: u32,
    pub endpoint: String,
}

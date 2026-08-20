use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 运行时状态文件路径配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlStateConfig {
    #[serde(default = "default_state_file")]
    pub state_file: PathBuf,
}

fn default_state_file() -> PathBuf {
    PathBuf::from("data/control-state.json")
}

impl crate::common::config::Config for ControlStateConfig {}

impl Default for ControlStateConfig {
    fn default() -> Self {
        Self {
            state_file: default_state_file(),
        }
    }
}

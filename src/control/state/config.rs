//! Configuration fields and generated documentation for control::state.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

/// 运行时状态文件路径配置。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ControlStateConfig {
    /// Persistent control state JSON file, relative to operation_directory.root.
    #[serde(default = "default_state_file")]
    pub state_file: PathBuf,
}

fn default_state_file() -> PathBuf {
    PathBuf::from("data/control-state.json")
}

impl crate::common::config::Config for ControlStateConfig {}

impl ControlStateConfig {
    pub fn resolve_state_file(
        &self,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> PathBuf {
        directory.resolve(&self.state_file)
    }
}

impl Default for ControlStateConfig {
    fn default() -> Self {
        Self {
            state_file: default_state_file(),
        }
    }
}

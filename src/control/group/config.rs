//! Configuration fields and generated documentation for control::group.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::ModeEnable;

/// 服务组剧本隔离配置。
#[derive(Debug, Clone, toml_config_fill::Config, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupScriptsConfig {
    /// Optional group script directory, relative to operation_directory.root. Omit to use the group default directory.
    #[serde(default)]
    pub root: Option<PathBuf>,
    /// Script IDs eligible for replay in this group. An empty list includes all scripts in the group store.
    #[serde(default)]
    pub candidates: Vec<String>,
}

/// 服务组配置（config.toml 的 `[service_groups.<id>]`）；缺省字段继承默认组。
#[derive(Debug, Clone, toml_config_fill::Config, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceGroupConfig {
    /// Optional runtime policy for this group. Omit to inherit the default group policy.
    #[serde(default)]
    pub policy: Option<RuntimePolicy>,
    /// Enable individual mode endpoints. If this table is omitted, all modes are enabled. If provided, omitted switches are disabled.
    #[serde(default = "ModeEnable::all")]
    pub mode_enable: ModeEnable,
    /// Script directory and candidate selection for this group.
    #[serde(default)]
    pub scripts: GroupScriptsConfig,
}

/// 创建服务组的控制面请求（POST /internal/groups）。
#[derive(Debug, Clone, Deserialize, Default, Serialize)]
pub struct CreateGroupRequest {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(flatten)]
    pub config: ServiceGroupConfig,
}

impl crate::common::config::Config for GroupScriptsConfig {}
impl crate::common::config::Config for ServiceGroupConfig {}

impl Default for GroupScriptsConfig {
    fn default() -> Self {
        Self {
            root: None,
            candidates: Vec::new(),
        }
    }
}

impl Default for ServiceGroupConfig {
    fn default() -> Self {
        Self {
            policy: None,
            mode_enable: ModeEnable::all(),
            scripts: Default::default(),
        }
    }
}

impl GroupScriptsConfig {
    pub fn resolve_root(
        &self,
        fallback: PathBuf,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> PathBuf {
        directory.resolve(self.root.as_ref().unwrap_or(&fallback))
    }
}

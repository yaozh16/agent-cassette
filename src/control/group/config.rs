use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::config::default_mode_enable;

/// 服务组剧本隔离配置。
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupScriptsConfig {
    #[serde(default)]
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub candidates: Vec<String>,
}

/// 服务组配置（config.toml 的 `[service_groups.<id>]`）；缺省字段继承默认组。
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceGroupConfig {
    #[serde(default)]
    pub policy: Option<RuntimePolicy>,
    /// 各模式启用开关；未列出的模式视为禁用，字段整体缺省 = 全部启用。
    #[serde(default = "default_mode_enable")]
    pub mode_enable: BTreeMap<String, bool>,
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
            mode_enable: crate::gateway::router::config::default_mode_enable(),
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

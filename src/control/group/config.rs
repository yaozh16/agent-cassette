use std::path::PathBuf;

use serde::Deserialize;

use crate::control::runtime::policy::RuntimePolicy;

/// 服务组剧本隔离配置。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct GroupScriptsConfig {
    #[serde(default)]
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub candidates: Vec<String>,
}

/// 服务组配置（config.toml 的 `[service_groups.<id>]`）；缺省字段继承默认组。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ServiceGroupConfig {
    #[serde(default)]
    pub policy: Option<RuntimePolicy>,
    #[serde(default)]
    pub enabled_modes: Vec<String>,
    #[serde(default)]
    pub scripts: GroupScriptsConfig,
}

/// 创建服务组的控制面请求（POST /internal/groups）。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct CreateGroupRequest {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(flatten)]
    pub config: ServiceGroupConfig,
}

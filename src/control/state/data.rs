//! 控制面持久快照及启动配置种子。
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::control::group::ServiceGroupConfig;
use crate::control::runtime::policy::RuntimePolicy;
use crate::gateway::router::ModeEnable;
use crate::proxy::governance::GovernanceConfig;

/// 状态文件格式版本（演进时递增并做迁移）。
pub const FORMAT_VERSION: u32 = 1;

/// 运行时控制面状态快照（单文件 JSON 全量重写）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ControlState {
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_policy: Option<RuntimePolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_mode_enable: Option<ModeEnable>,
    #[serde(default)]
    pub groups: HashMap<String, ServiceGroupConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub governance: Option<GovernanceConfig>,
}

fn default_format_version() -> u32 {
    FORMAT_VERSION
}

impl ControlState {
    /// 从静态 config.toml 组装首启种子（默认组策略 / 服务组 / 治理）。
    pub fn seed(
        default_policy: RuntimePolicy,
        default_mode_enable: ModeEnable,
        groups: HashMap<String, ServiceGroupConfig>,
        governance: GovernanceConfig,
    ) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            default_policy: Some(default_policy),
            default_mode_enable: Some(default_mode_enable),
            groups,
            governance: Some(governance),
        }
    }

    /// 空状态判定：首启或文件损坏回落（种子写入后 default_policy 恒有值）。
    pub fn is_empty(&self) -> bool {
        self.default_policy.is_none()
            && self.default_mode_enable.is_none()
            && self.governance.is_none()
            && self.groups.is_empty()
    }
}

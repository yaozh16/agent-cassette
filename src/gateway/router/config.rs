use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;
use crate::control::runtime::policy::Mode;

/// 全部模式（record 复用 forward 后端；replay-proxy 复用 replay 后端）。
pub const KNOWN_MODES: [&str; 5] = ["forward", "record", "replay", "replay-proxy", "mixed"];

/// 模式启用默认值：全部开启。
pub(crate) fn default_mode_enable() -> BTreeMap<String, bool> {
    KNOWN_MODES.iter().map(|m| (m.to_string(), true)).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouterConfig {
    #[serde(default)]
    pub default_mode: Mode,
    /// 各模式启用开关；未列出的模式视为禁用，字段整体缺省 = 全部启用。
    #[serde(default = "default_mode_enable")]
    pub mode_enable: BTreeMap<String, bool>,
}

impl crate::common::config::Config for RouterConfig {
    fn validate(&self) -> Result<()> {
        if !self
            .mode_enable
            .get(self.default_mode.as_str())
            .copied()
            .unwrap_or(false)
        {
            return Err(crate::common::helpers::error::Error::Invalid(format!(
                "gateway.router.default_mode '{}' must be enabled in mode_enable",
                self.default_mode.as_str()
            )));
        }
        for key in self.mode_enable.keys() {
            if !KNOWN_MODES.contains(&key.as_str()) {
                return Err(crate::common::helpers::error::Error::Invalid(format!(
                    "gateway.router.mode_enable: unknown mode '{key}'"
                )));
            }
        }
        Ok(())
    }
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self {
            default_mode: Mode::default(),
            mode_enable: default_mode_enable(),
        }
    }
}

//! 网关默认路由及各入口的启用开关。

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;
use crate::control::runtime::policy::Mode;

/// 显式配置时，只启用值为 true 的入口。
#[derive(Debug, Clone, Default, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ModeEnable {
    /// Enable upstream forwarding endpoints.
    forward: bool,
    /// Enable upstream forwarding with response timing adjustments.
    mixed: bool,
    /// Enable forwarding endpoints that record responses into scripts.
    record: bool,
    /// Enable script replay endpoints.
    replay: bool,
    /// Enable script replay synchronized with a real upstream probe.
    replay_proxy: bool,
}

impl ModeEnable {
    pub(crate) fn all() -> Self {
        Self {
            forward: true,
            mixed: true,
            record: true,
            replay: true,
            replay_proxy: true,
        }
    }

    pub(crate) fn enabled_names(&self) -> impl Iterator<Item = &'static str> {
        [
            ("forward", self.forward),
            ("mixed", self.mixed),
            ("record", self.record),
            ("replay", self.replay),
            ("replay-proxy", self.replay_proxy),
        ]
        .into_iter()
        .filter_map(|(name, enabled)| enabled.then_some(name))
    }

    pub(crate) fn enabled(&self, name: &str) -> bool {
        self.enabled_names().any(|mode| mode == name)
    }
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouterConfig {
    /// Request mode: forward = upstream response, replay = script response, mixed = shaped upstream response, replay-proxy = probe-synchronized script response. Must be enabled in mode_enable.
    #[serde(default)]
    pub default_mode: Mode,
    /// Enable individual mode endpoints. If this table is omitted, all modes are enabled. If provided, omitted switches are disabled.
    #[serde(default = "ModeEnable::all")]
    pub mode_enable: ModeEnable,
}

impl crate::common::config::Config for RouterConfig {
    fn validate(&self) -> Result<()> {
        if !self.mode_enable.enabled(self.default_mode.as_str()) {
            return Err(crate::common::helpers::error::Error::Invalid(format!(
                "gateway.router.default_mode '{}' must be enabled in mode_enable",
                self.default_mode.as_str()
            )));
        }
        Ok(())
    }
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self {
            default_mode: Mode::default(),
            mode_enable: ModeEnable::all(),
        }
    }
}

//! 工具配置按子模块组合。
use super::{protocol, trace};
use crate::common::config::Config;
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Default, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ToolConfig {
    /// E2B sandbox connection settings.
    pub(crate) protocol: protocol::Config,
    /// Tool trace storage settings.
    pub(crate) trace: trace::Config,
}
impl Config for ToolConfig {}

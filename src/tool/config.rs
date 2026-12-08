//! 工具配置按子模块组合。
use super::{protocol, trace};
use crate::common::config::Config;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ToolConfig {
    pub(crate) protocol: protocol::Config,
    pub(crate) trace: trace::Config,
}
impl Config for ToolConfig {}

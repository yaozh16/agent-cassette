//! 工具 trace 资产目录。
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    pub root: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            root: "data/tool".into(),
        }
    }
}

//! 工具 trace 资产目录。
use schemars::JsonSchema;
use serde::Serialize;
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    /// Tool trace directory, relative to operation_directory.root.
    pub root: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            root: "data/tool".into(),
        }
    }
}

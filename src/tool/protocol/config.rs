//! 沙箱端点由部署者分配，凭据从环境读取。
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    /// 会话使用首个端点。主动执行按实例序号循环分配端点。
    pub(super) targets: Vec<Target>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    /// 已分配的 E2B 沙箱 envd HTTP(S) 根地址。
    pub sandbox_url: String,
    /// 保存沙箱访问令牌的环境变量名。
    pub token_env: Option<String>,
}

//! 沙箱端点由部署者分配，凭据从环境读取。
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    /// Allocated E2B sandbox endpoints. Sessions use the first endpoint. Active runs distribute instances cyclically across endpoints. An empty list provides no execution endpoint.
    pub(super) targets: Vec<Target>,
}

#[derive(Clone, Debug, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    /// Allocated E2B sandbox envd HTTP(S) base URL.
    pub sandbox_url: String,
    /// Optional environment variable containing the sandbox access token. Omit when the sandbox requires no token.
    pub token_env: Option<String>,
}

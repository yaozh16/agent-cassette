use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    /// 首启候选的显示名称；不用于猜测协议或模型。
    pub provider: String,
    /// 首启注册前必须在真实模型目录中存在的默认模型。
    pub model: String,
    /// 首启候选的 Provider API 基础 URL。
    pub api_base: String,
    /// 首启候选的凭据环境变量名；只保存引用，不保存 Key。
    pub api_key_env: String,
}

impl crate::common::config::Config for ProviderConfig {
    fn validate(&self) -> Result<()> {
        if self.provider.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "proxy.provider.provider must not be empty".into(),
            ));
        }
        if self.api_base.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "proxy.provider.api_base must not be empty".into(),
            ));
        }
        if self.api_key_env.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "proxy.provider.api_key_env must not be empty".into(),
            ));
        }
        if self.model.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "proxy.provider.model must not be empty".into(),
            ));
        }
        Ok(())
    }
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            provider: String::new(),
            model: String::new(),
            api_base: String::new(),
            api_key_env: String::new(),
        }
    }
}

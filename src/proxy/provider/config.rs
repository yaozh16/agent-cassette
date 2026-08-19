use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_api_base")]
    pub api_base: String,
    #[serde(default = "default_api_key_env")]
    pub api_key_env: String,
}

fn default_provider() -> String {
    "dashscope".to_string()
}

fn default_model() -> String {
    "GLM-5.2".to_string()
}

fn default_api_base() -> String {
    "http://113.46.219.251:8080/v1".to_string()
}

fn default_api_key_env() -> String {
    "DASHSCOPE_API_KEY".to_string()
}

impl crate::common::config::Config for ProviderConfig {
    fn validate(&self) -> Result<()> {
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
            provider: default_provider(),
            model: default_model(),
            api_base: default_api_base(),
            api_key_env: default_api_key_env(),
        }
    }
}

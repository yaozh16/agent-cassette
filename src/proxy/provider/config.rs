use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    pub provider: String,
    pub model: String,
    pub api_base: String,
    pub api_key_env: String,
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
            provider: String::new(),
            model: String::new(),
            api_base: String::new(),
            api_key_env: String::new(),
        }
    }
}

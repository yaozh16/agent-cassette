//! Configuration fields and generated documentation for proxy::provider.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    /// Display name of the upstream registered on first startup. Does not determine its protocol or model.
    pub provider: String,
    /// Default model ID. Must exist in the real upstream model catalog before registration.
    pub model: String,
    /// Provider API base URL used for first-start registration.
    pub api_base: String,
    /// Name of the environment variable containing the provider API key. Store the variable name here, not the key.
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

impl ProviderConfig {
    pub(crate) fn template() -> Self {
        Self {
            provider: "CHANGE_ME".into(),
            model: "CHANGE_ME".into(),
            api_base: "CHANGE_ME".into(),
            api_key_env: "CHANGE_ME".into(),
        }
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

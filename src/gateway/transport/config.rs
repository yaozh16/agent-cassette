use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransportConfig {
    pub listen_addr: String,
    #[serde(default)]
    pub tls_cert: Option<PathBuf>,
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
}

impl crate::common::config::Config for TransportConfig {
    fn validate(&self) -> Result<()> {
        if self.listen_addr.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "gateway.transport.listen_addr must not be empty".into(),
            ));
        }
        Ok(())
    }
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            listen_addr: String::new(),
            tls_cert: None,
            tls_key: None,
        }
    }
}

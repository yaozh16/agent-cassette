use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransportConfig {
    #[serde(default = "default_listen")]
    pub listen_addr: String,
    /// 可选：TLS 证书路径（与 tls_key 同时给出时启用 HTTPS）。
    #[serde(default)]
    pub tls_cert: Option<PathBuf>,
    /// 可选：TLS 私钥路径。
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
}

fn default_listen() -> String {
    "127.0.0.1:8080".to_string()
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
            listen_addr: default_listen(),
            tls_cert: None,
            tls_key: None,
        }
    }
}

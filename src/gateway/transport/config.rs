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
        if self.tls_cert.is_some() != self.tls_key.is_some() {
            return Err(crate::common::helpers::error::Error::configuration(
                "tls",
                "tls_cert and tls_key to be configured together",
                "tls_cert = \"cert.pem\" and tls_key = \"key.pem\"",
                format!("tls_cert={:?}, tls_key={:?}", self.tls_cert, self.tls_key),
            ));
        }
        let address = self.effective_listen_addr();
        if address.is_empty() {
            return Err(crate::common::helpers::error::Error::configuration(
                "listen_addr",
                "an IP socket address or a port",
                "\"127.0.0.1:8080\" or \"8080\"",
                "\"\"",
            ));
        }
        address.parse::<std::net::SocketAddr>().map_err(|_| {
            crate::common::helpers::error::Error::configuration(
                "listen_addr",
                "an IP socket address or a port",
                "\"127.0.0.1:8080\" or \"8080\"",
                format!("{:?}", self.listen_addr),
            )
        })?;
        Ok(())
    }
}

impl TransportConfig {
    pub fn effective_listen_addr(&self) -> String {
        let address = self.listen_addr.trim();
        match address.parse::<u16>() {
            Ok(port) => format!("127.0.0.1:{port}"),
            Err(_) => address.to_string(),
        }
    }

    pub fn resolve_tls_paths(
        &self,
        directory: &crate::common::operation_directory::OperationDirectory,
    ) -> (Option<PathBuf>, Option<PathBuf>) {
        (
            self.tls_cert.as_ref().map(|path| directory.resolve(path)),
            self.tls_key.as_ref().map(|path| directory.resolve(path)),
        )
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

//! Configuration fields and generated documentation for gateway::transport.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::Result;

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransportConfig {
    /// Listen IP address and port, such as 127.0.0.1:28652. A bare port binds to 127.0.0.1.
    #[serde(default = "default_listen")]
    pub listen_addr: String,
    /// Optional TLS certificate file, relative to operation_directory.root. Set together with tls_key to enable HTTPS.
    #[serde(default)]
    pub tls_cert: Option<PathBuf>,
    /// Optional TLS private key file, relative to operation_directory.root. Must be configured together with tls_cert.
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
}

fn default_listen() -> String {
    "127.0.0.1:28652".to_string()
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
                "\"127.0.0.1:28652\" or \"28652\"",
                "\"\"",
            ));
        }
        address.parse::<std::net::SocketAddr>().map_err(|_| {
            crate::common::helpers::error::Error::configuration(
                "listen_addr",
                "an IP socket address or a port",
                "\"127.0.0.1:28652\" or \"28652\"",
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

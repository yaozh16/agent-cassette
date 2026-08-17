use std::sync::Arc;

use crate::common::helpers::error::{Error, Result};

pub trait CredentialVault: Send + Sync {
    fn api_key(&self, key_env: &str) -> Result<String>;
}

/// 环境变量凭据保管（密钥不落盘）。
pub struct EnvVault;

impl CredentialVault for EnvVault {
    fn api_key(&self, key_env: &str) -> Result<String> {
        std::env::var(key_env).map_err(|_| Error::Invalid(format!("env {key_env} not set")))
    }
}

pub fn create_vault() -> Arc<dyn CredentialVault> {
    Arc::new(EnvVault)
}

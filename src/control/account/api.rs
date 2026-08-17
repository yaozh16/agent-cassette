use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::config::AccountControlConfig;
use super::health::{HealthChecker, HealthStatus};
use super::vault::CredentialVault;

pub struct AccountControl {
    vault: Arc<dyn CredentialVault>,
    health: Arc<dyn HealthChecker>,
}

impl AccountControl {
    pub fn api_key(&self, key_env: &str) -> Result<String> {
        self.vault.api_key(key_env)
    }

    pub async fn health_check(&self, base_url: &str) -> Result<HealthStatus> {
        self.health.check(base_url).await
    }
}

pub fn create_account_control(
    _cfg: &AccountControlConfig,
    vault: Arc<dyn CredentialVault>,
) -> Arc<AccountControl> {
    Arc::new(AccountControl {
        vault,
        health: Arc::new(super::health::SimpleHealthChecker::new()),
    })
}

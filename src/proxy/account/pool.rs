use std::sync::Arc;

use crate::common::helpers::error::{Error, Result};

use super::super::provider::ProviderConfig;
use super::config::AccountConfig;

#[derive(Debug, Clone)]
pub struct Account {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub api_key: String,
}

pub trait AccountManager: Send + Sync {
    fn select(&self) -> Result<Account>;
}

/// 初版：单账号直连（对应 UC-01 前置），账号池由 UC-13 扩展。
pub struct SingleAccountManager {
    account: Account,
}

impl AccountManager for SingleAccountManager {
    fn select(&self) -> Result<Account> {
        Ok(self.account.clone())
    }
}

pub fn create_account_manager(
    _cfg: &AccountConfig,
    provider_cfg: &ProviderConfig,
) -> Result<Arc<dyn AccountManager>> {
    let key = std::env::var(&provider_cfg.api_key_env)
        .map_err(|_| Error::Invalid(format!("env {} not set", provider_cfg.api_key_env)))?;
    let account = Account {
        provider: provider_cfg.provider.clone(),
        model: provider_cfg.model.clone(),
        base_url: provider_cfg.api_base.clone(),
        api_key: key,
    };
    Ok(Arc::new(SingleAccountManager { account }))
}

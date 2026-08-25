use std::sync::Arc;

use async_trait::async_trait;

use crate::common::helpers::error::Result;
use crate::upstream::{UpstreamInput, UpstreamRecord, UpstreamService, UpstreamTestResult};

use super::config::AccountControlConfig;
use super::health::{HealthChecker, HealthStatus};
use super::vault::CredentialVault;

#[async_trait]
pub trait AccountControl: Send + Sync {
    fn api_key(&self, key_env: &str) -> Result<String>;
    async fn health_check(&self, base_url: &str) -> Result<HealthStatus>;
    async fn list_upstreams(&self) -> Result<Vec<UpstreamRecord>>;
    async fn register_upstream(&self, input: UpstreamInput) -> Result<UpstreamRecord>;
    async fn replace_upstream(&self, id: &str, input: UpstreamInput) -> Result<UpstreamRecord>;
    async fn remove_upstream(&self, id: &str) -> Result<()>;
    async fn set_default_upstream(&self, id: &str) -> Result<UpstreamRecord>;
    async fn test_upstream(&self, id: &str) -> Result<UpstreamTestResult>;
}

struct DefaultAccountControl {
    vault: Arc<dyn CredentialVault>,
    health: Arc<dyn HealthChecker>,
    upstreams: Arc<dyn UpstreamService>,
}

#[async_trait]
impl AccountControl for DefaultAccountControl {
    fn api_key(&self, key_env: &str) -> Result<String> {
        self.vault.api_key(key_env)
    }

    async fn health_check(&self, base_url: &str) -> Result<HealthStatus> {
        self.health.check(base_url).await
    }

    async fn list_upstreams(&self) -> Result<Vec<UpstreamRecord>> {
        self.upstreams.list().await
    }

    async fn register_upstream(&self, input: UpstreamInput) -> Result<UpstreamRecord> {
        self.upstreams.register(input).await
    }

    async fn replace_upstream(&self, id: &str, input: UpstreamInput) -> Result<UpstreamRecord> {
        self.upstreams.replace(id, input).await
    }

    async fn remove_upstream(&self, id: &str) -> Result<()> {
        self.upstreams.remove(id).await
    }

    async fn set_default_upstream(&self, id: &str) -> Result<UpstreamRecord> {
        self.upstreams.set_default(id).await
    }

    async fn test_upstream(&self, id: &str) -> Result<UpstreamTestResult> {
        self.upstreams.test(id).await
    }
}

pub fn create_account_control(
    _cfg: &AccountControlConfig,
    vault: Arc<dyn CredentialVault>,
    upstreams: Arc<dyn UpstreamService>,
) -> Arc<dyn AccountControl> {
    Arc::new(DefaultAccountControl {
        vault,
        health: Arc::new(super::health::SimpleHealthChecker::new()),
        upstreams,
    })
}

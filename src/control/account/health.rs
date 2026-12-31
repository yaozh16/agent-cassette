use async_trait::async_trait;

use crate::common::helpers::error::{Error, Result};

#[derive(Debug, Clone)]
pub enum HealthStatus {
    Healthy,
    Unhealthy(String),
}

#[async_trait]
pub trait HealthChecker: Send + Sync {
    async fn check(&self, base_url: &str) -> Result<HealthStatus>;
}

/// 探测 Provider 基础地址可达性（GET /models）。
pub struct SimpleHealthChecker {
    client: reqwest::Client,
}

impl SimpleHealthChecker {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl HealthChecker for SimpleHealthChecker {
    async fn check(&self, base_url: &str) -> Result<HealthStatus> {
        let url = format!("{}/models", base_url.trim_end_matches('/'));
        match self.client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => Ok(HealthStatus::Healthy),
            Ok(resp) => Ok(HealthStatus::Unhealthy(format!("status {}", resp.status()))),
            Err(e) => Err(Error::Provider(format!("health check {url}: {e}"))),
        }
    }
}

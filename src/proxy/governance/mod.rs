//! 访问治理（限流 / 计费）。

use std::sync::Arc;

use crate::common::helpers::error::Result;

pub mod billing;
pub mod config;
pub mod quota;

pub use config::*;

#[derive(Debug, Clone, Copy)]
pub struct GovernanceRequest<'a> {
    pub session_id: &'a str,
    pub request_id: &'a str,
    pub account: &'a str,
}

pub trait Governance: Send + Sync {
    fn check(&self, req: &GovernanceRequest) -> Result<()>;
    fn bill(&self, req: &GovernanceRequest, tokens: u64);
    fn billed_tokens(&self) -> u64 {
        0
    }
    /// 运行期替换治理参数（开关 / 速率 / 突发容量）。
    fn update(&self, cfg: GovernanceConfig) -> Result<()>;
    fn config(&self) -> GovernanceConfig;
}

/// 启用治理：令牌桶限流 + 计费统计。
pub struct TokenBucketGovernance {
    cfg: std::sync::RwLock<GovernanceConfig>,
    quota: Arc<dyn quota::QuotaLimiter>,
    billing: Arc<billing::BillingCounter>,
}

impl Governance for TokenBucketGovernance {
    fn check(&self, req: &GovernanceRequest) -> Result<()> {
        if self.cfg.read().map(|c| c.enabled).unwrap_or(false) {
            self.quota.check(req.account)
        } else {
            Ok(())
        }
    }

    fn bill(&self, _req: &GovernanceRequest, tokens: u64) {
        self.billing.record(tokens);
    }

    fn billed_tokens(&self) -> u64 {
        self.billing.total()
    }

    fn update(&self, cfg: GovernanceConfig) -> Result<()> {
        self.quota.set_params(cfg.rate_per_sec, cfg.burst);
        *self.cfg.write().map_err(|_| {
            crate::common::helpers::error::Error::Internal("governance lock poisoned".into())
        })? = cfg;
        Ok(())
    }

    fn config(&self) -> GovernanceConfig {
        self.cfg.read().map(|c| c.clone()).unwrap_or_default()
    }
}

pub fn create_governance(cfg: &GovernanceConfig) -> Arc<dyn Governance> {
    Arc::new(TokenBucketGovernance {
        cfg: std::sync::RwLock::new(cfg.clone()),
        quota: Arc::new(quota::TokenBucketLimiter::new(cfg.rate_per_sec, cfg.burst)),
        billing: Arc::new(billing::BillingCounter::new()),
    })
}

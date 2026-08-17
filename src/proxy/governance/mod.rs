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
}

/// 初版治理：不限流、不计费（对应 UC-13 初期简化）。
pub struct NoopGovernance;

impl Governance for NoopGovernance {
    fn check(&self, _req: &GovernanceRequest) -> Result<()> {
        Ok(())
    }

    fn bill(&self, _req: &GovernanceRequest, _tokens: u64) {}
}

/// 启用治理：令牌桶限流 + 计费统计。
pub struct TokenBucketGovernance {
    quota: Arc<dyn quota::QuotaLimiter>,
    billing: Arc<billing::BillingCounter>,
}

impl Governance for TokenBucketGovernance {
    fn check(&self, req: &GovernanceRequest) -> Result<()> {
        self.quota.check(req.account)
    }

    fn bill(&self, _req: &GovernanceRequest, tokens: u64) {
        self.billing.record(tokens);
    }

    fn billed_tokens(&self) -> u64 {
        self.billing.total()
    }
}

pub fn create_governance(cfg: &GovernanceConfig) -> Arc<dyn Governance> {
    if cfg.enabled {
        Arc::new(TokenBucketGovernance {
            quota: Arc::new(quota::TokenBucketLimiter::new(cfg.rate_per_sec, cfg.burst)),
            billing: Arc::new(billing::BillingCounter::new()),
        })
    } else {
        Arc::new(NoopGovernance)
    }
}

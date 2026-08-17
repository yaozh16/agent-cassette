use crate::common::helpers::error::Result;

/// 账户级限流（初版不启用，接口预留）。
pub trait RateLimiter: Send + Sync {
    fn check(&self, key: &str) -> Result<()>;
}

pub struct NoopRateLimiter;

impl RateLimiter for NoopRateLimiter {
    fn check(&self, _key: &str) -> Result<()> {
        Ok(())
    }
}

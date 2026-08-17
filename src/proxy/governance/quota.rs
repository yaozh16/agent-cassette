use std::sync::Mutex;
use std::time::Instant;

use crate::common::helpers::error::Result;

/// 账户限流。
pub trait QuotaLimiter: Send + Sync {
    fn check(&self, account: &str) -> Result<()>;
}

struct BucketState {
    tokens: f64,
    last: Instant,
}

/// 令牌桶限流：按速率补充令牌、突发容量封顶。
pub struct TokenBucketLimiter {
    rate: f64,
    capacity: f64,
    state: Mutex<BucketState>,
}

impl TokenBucketLimiter {
    pub fn new(rate_per_sec: u64, burst: u64) -> Self {
        Self {
            rate: rate_per_sec as f64,
            capacity: burst as f64,
            state: Mutex::new(BucketState {
                tokens: burst as f64,
                last: Instant::now(),
            }),
        }
    }

    fn try_acquire(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let now = Instant::now();
        let elapsed = now.duration_since(state.last).as_secs_f64();
        state.last = now;
        state.tokens = (state.tokens + elapsed * self.rate).min(self.capacity);
        if state.tokens >= 1.0 {
            state.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

impl QuotaLimiter for TokenBucketLimiter {
    fn check(&self, _account: &str) -> Result<()> {
        if self.try_acquire() {
            Ok(())
        } else {
            Err(crate::common::helpers::error::Error::Invalid(
                "rate limited".into(),
            ))
        }
    }
}

pub struct NoopQuota;

impl QuotaLimiter for NoopQuota {
    fn check(&self, _account: &str) -> Result<()> {
        Ok(())
    }
}

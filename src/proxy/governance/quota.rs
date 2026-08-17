use std::sync::Mutex;
use std::time::Instant;

use crate::common::helpers::error::Result;

/// 账户限流。
pub trait QuotaLimiter: Send + Sync {
    fn check(&self, account: &str) -> Result<()>;
    /// 运行期调整令牌桶参数（速率与突发容量）。
    fn set_params(&self, rate_per_sec: u64, burst: u64);
}

struct BucketState {
    tokens: f64,
    last: Instant,
    rate: f64,
    capacity: f64,
}

/// 令牌桶限流：按速率补充令牌、突发容量封顶。
pub struct TokenBucketLimiter {
    state: Mutex<BucketState>,
}

impl TokenBucketLimiter {
    pub fn new(rate_per_sec: u64, burst: u64) -> Self {
        Self {
            state: Mutex::new(BucketState {
                tokens: burst as f64,
                last: Instant::now(),
                rate: rate_per_sec as f64,
                capacity: burst as f64,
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
        state.tokens = (state.tokens + elapsed * state.rate).min(state.capacity);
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

    fn set_params(&self, rate_per_sec: u64, burst: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.rate = rate_per_sec as f64;
            state.capacity = burst as f64;
            state.tokens = state.tokens.min(burst as f64);
        }
    }
}

pub struct NoopQuota;

impl QuotaLimiter for NoopQuota {
    fn check(&self, _account: &str) -> Result<()> {
        Ok(())
    }

    fn set_params(&self, _rate_per_sec: u64, _burst: u64) {}
}

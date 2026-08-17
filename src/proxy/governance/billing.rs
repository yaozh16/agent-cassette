use std::sync::atomic::{AtomicU64, Ordering};

/// 计费统计（初版仅计数，接口预留）。
pub struct BillingCounter {
    tokens: AtomicU64,
}

impl BillingCounter {
    pub fn new() -> Self {
        Self {
            tokens: AtomicU64::new(0),
        }
    }

    pub fn record(&self, n: u64) {
        self.tokens.fetch_add(n, Ordering::Relaxed);
    }

    pub fn total(&self) -> u64 {
        self.tokens.load(Ordering::Relaxed)
    }
}

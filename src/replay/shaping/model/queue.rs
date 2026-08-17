use super::config::QueueConfig;

/// 阻塞 / 排队模型：并发超过上限时按超出比例放大延迟。
pub struct QueueModel {
    limit: usize,
}

impl QueueModel {
    pub fn new(cfg: &QueueConfig) -> Self {
        Self { limit: cfg.limit }
    }

    pub fn ttft_adjust(&self, base: u64, concurrency: usize) -> u64 {
        if concurrency <= self.limit {
            base
        } else {
            base + (concurrency - self.limit) as u64 * base / 10
        }
    }
}

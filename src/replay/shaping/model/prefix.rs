use super::config::PrefixConfig;

/// 前缀长度模型：按前缀长度估算 prefill 增量耗时。
pub struct PrefixModel {
    tokens_per_ms: f64,
}

impl PrefixModel {
    pub fn new(cfg: &PrefixConfig) -> Self {
        Self {
            tokens_per_ms: cfg.tokens_per_ms.max(0.001),
        }
    }

    pub fn ttft_adjust(&self, base: u64, prefix_len: usize) -> u64 {
        base + (prefix_len as f64 / self.tokens_per_ms) as u64
    }
}

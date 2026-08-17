use super::config::KvConfig;

/// KV 策略模型：前缀缓存命中率越高，prefill 开销越小。
pub struct KvModel {
    cache_hit_rate: f64,
}

impl KvModel {
    pub fn new(cfg: &KvConfig) -> Self {
        Self {
            cache_hit_rate: cfg.cache_hit_rate.clamp(0.0, 1.0),
        }
    }

    pub fn ttft_adjust(&self, base: u64) -> u64 {
        (base as f64 * (1.0 - self.cache_hit_rate)) as u64
    }
}

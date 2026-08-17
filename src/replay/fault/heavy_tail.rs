use crate::replay::rng::SeededRng;

use super::super::shaping::ChunkTiming;
use super::FaultInjector;

/// 重尾延迟注入：部分 chunk 叠加大幅延迟。
pub struct HeavyTail {
    ms: u32,
    prob: f64,
}

impl HeavyTail {
    pub fn new(ms: u32, prob: f64) -> Self {
        Self { ms, prob }
    }
}

impl FaultInjector for HeavyTail {
    fn inject(&self, timings: &mut Vec<ChunkTiming>, rng: &mut SeededRng) -> Option<usize> {
        for t in timings.iter_mut().skip(1) {
            if rng.next_f64() < self.prob {
                t.delay_ms = t.delay_ms.saturating_add(self.ms as u64);
            }
        }
        None
    }
}

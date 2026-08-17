use crate::replay::rng::SeededRng;

use super::super::shaping::ChunkTiming;
use super::FaultInjector;

/// mid-stream 停顿注入：指定位置插入固定停顿。
pub struct MidStream {
    after: Option<usize>,
}

impl MidStream {
    pub fn new(after: Option<usize>) -> Self {
        Self { after }
    }
}

impl FaultInjector for MidStream {
    fn inject(&self, timings: &mut Vec<ChunkTiming>, _rng: &mut SeededRng) -> Option<usize> {
        if let Some(after) = self.after {
            if let Some(t) = timings.iter_mut().find(|t| t.index == after) {
                t.delay_ms = t.delay_ms.saturating_add(1000);
            }
        }
        None
    }
}

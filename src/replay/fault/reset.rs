use crate::replay::rng::SeededRng;

use super::super::shaping::ChunkTiming;
use super::FaultInjector;

/// 连接重置注入：指定位置提前终止流。
pub struct Reset {
    after: Option<usize>,
}

impl Reset {
    pub fn new(after: Option<usize>) -> Self {
        Self { after }
    }
}

impl FaultInjector for Reset {
    fn inject(&self, _timings: &mut Vec<ChunkTiming>, _rng: &mut SeededRng) -> Option<usize> {
        self.after
    }
}

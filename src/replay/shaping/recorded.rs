use crate::common::contracts::script::ScriptNode;

use super::shaper::{LatencyShaper, ResponsePlan};
use super::types::{ChunkTiming, ShapeContext};

/// 录制时序整形：按剧本录制的逐 chunk 时间戳回放（保真度最高档）。
pub struct RecordedShaper;

impl LatencyShaper for RecordedShaper {
    fn plan(&self, node: &ScriptNode, _ctx: &ShapeContext) -> ResponsePlan {
        ResponsePlan::Timed(self.schedule(node))
    }
}

impl RecordedShaper {
    fn schedule(&self, node: &ScriptNode) -> Vec<ChunkTiming> {
        let mut prev = 0u64;
        node.response
            .chunks
            .iter()
            .enumerate()
            .map(|(index, c)| {
                let ts = c.ts_ms as u64;
                let delay = ts.saturating_sub(prev);
                prev = ts;
                ChunkTiming {
                    index,
                    delay_ms: delay,
                }
            })
            .collect()
    }
}

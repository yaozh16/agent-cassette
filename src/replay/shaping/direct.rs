use crate::common::contracts::script::ScriptNode;

use super::config::DirectConfig;
use super::shaper::{LatencyShaper, ResponsePlan};
use super::types::{ChunkTiming, ShapeContext};

/// 直接指标整形：固定 TTFT / TPOT 逐 chunk 定时计划。
pub struct DirectShaper {
    ttft_ms: u64,
    tpot_ms: u64,
}

impl DirectShaper {
    pub fn new(cfg: &DirectConfig) -> Self {
        Self {
            ttft_ms: cfg.ttft_ms as u64,
            tpot_ms: cfg.tpot_ms as u64,
        }
    }
}

impl LatencyShaper for DirectShaper {
    fn plan(&self, node: &ScriptNode, ctx: &ShapeContext) -> ResponsePlan {
        ResponsePlan::Timed(self.schedule(node, ctx))
    }
}

impl DirectShaper {
    fn schedule(&self, node: &ScriptNode, ctx: &ShapeContext) -> Vec<ChunkTiming> {
        let ttft = ctx.ttft_override.unwrap_or(self.ttft_ms as u32) as u64;
        let tpot = ctx.tpot_override.unwrap_or(self.tpot_ms as u32) as u64;
        node.response
            .chunks
            .iter()
            .enumerate()
            .map(|(index, _)| ChunkTiming {
                index,
                delay_ms: if index == 0 { ttft } else { tpot },
            })
            .collect()
    }
}

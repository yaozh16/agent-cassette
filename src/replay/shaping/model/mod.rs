//! 模型化延迟计算。

pub mod config;
pub mod kv;
pub mod pd;
pub mod prefix;
pub mod queue;

pub use config::*;

use crate::common::contracts::script::ScriptNode;

use super::config::DirectConfig;
use super::shaper::{LatencyShaper, ResponsePlan};
use super::types::{ChunkTiming, ShapeContext};

/// 模型化整形：由队列 / KV / 前缀 / PD 模型计算 TTFT/TPOT。
pub struct ModelBasedShaper {
    base: DirectConfig,
    queue: queue::QueueModel,
    kv: kv::KvModel,
    prefix: prefix::PrefixModel,
    pd: pd::PdModel,
}

impl ModelBasedShaper {
    pub fn new(cfg: &ModelConfig) -> Self {
        Self {
            base: cfg.base.clone(),
            queue: queue::QueueModel::new(&cfg.queue),
            kv: kv::KvModel::new(&cfg.kv),
            prefix: prefix::PrefixModel::new(&cfg.prefix),
            pd: pd::PdModel::new(&cfg.pd),
        }
    }
}

impl LatencyShaper for ModelBasedShaper {
    fn plan(&self, node: &ScriptNode, ctx: &ShapeContext) -> ResponsePlan {
        ResponsePlan::Timed(self.schedule(node, ctx))
    }
}

impl ModelBasedShaper {
    fn schedule(&self, node: &ScriptNode, ctx: &ShapeContext) -> Vec<ChunkTiming> {
        let base_ttft = self.base.ttft_ms as u64;
        let base_tpot = self.base.tpot_ms as u64;
        let ttft = self.prefix.ttft_adjust(
            self.kv.ttft_adjust(
                self.queue
                    .ttft_adjust(self.pd.ttft_adjust(base_ttft), ctx.concurrency),
            ),
            ctx.prefix_len,
        );
        let tpot = self.pd.tpot_adjust(base_tpot);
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

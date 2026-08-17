//! 延迟整形。

use std::sync::Arc;

use crate::common::contracts::script::ScriptNode;

pub mod config;
pub mod direct;
pub mod model;
pub mod recorded;

pub use config::*;

#[derive(Debug, Clone)]
pub struct ChunkTiming {
    pub index: usize,
    pub delay_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ShapeContext {
    pub concurrency: usize,
    pub prefix_len: usize,
    /// 逐流独立整形参数（FR-05：逐流独立），未设置时回落全局配置。
    pub ttft_override: Option<u32>,
    pub tpot_override: Option<u32>,
}

pub trait LatencyShaper: Send + Sync {
    fn schedule(&self, node: &ScriptNode, ctx: &ShapeContext) -> Vec<ChunkTiming>;
}

pub fn create_shaper(cfg: &ShapingConfig) -> Arc<dyn LatencyShaper> {
    match cfg.mode.as_str() {
        "model" => Arc::new(model::ModelBasedShaper::new(&cfg.model)),
        "recorded" => Arc::new(recorded::RecordedShaper),
        _ => Arc::new(direct::DirectShaper::new(&cfg.direct)),
    }
}

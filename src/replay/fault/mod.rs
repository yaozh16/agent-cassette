//! 扰动注入。

use std::sync::Arc;

use crate::replay::rng::SeededRng;

use super::shaping::ChunkTiming;

pub mod config;
pub mod heavy_tail;
pub mod mid_stream;
pub mod reset;

pub use config::*;

pub trait FaultInjector: Send + Sync {
    /// 修改逐 chunk 时序，返回提前终止点（Some(n)：第 n 个 chunk 后终止）。
    fn inject(&self, timings: &mut Vec<ChunkTiming>, rng: &mut SeededRng) -> Option<usize>;
}

pub struct CombinedFault {
    enabled: bool,
    parts: Vec<Arc<dyn FaultInjector>>,
}

impl FaultInjector for CombinedFault {
    fn inject(&self, timings: &mut Vec<ChunkTiming>, rng: &mut SeededRng) -> Option<usize> {
        if !self.enabled {
            return None;
        }
        let mut reset = None;
        for part in &self.parts {
            if let Some(r) = part.inject(timings, rng) {
                reset = Some(r);
            }
        }
        reset
    }
}

pub fn create_fault(cfg: &FaultConfig) -> Arc<dyn FaultInjector> {
    let mut parts: Vec<Arc<dyn FaultInjector>> = Vec::new();
    if cfg.heavy_tail_ms > 0 && cfg.heavy_tail_prob > 0.0 {
        parts.push(Arc::new(heavy_tail::HeavyTail::new(
            cfg.heavy_tail_ms,
            cfg.heavy_tail_prob,
        )));
    }
    if cfg.mid_stream_after.is_some() {
        parts.push(Arc::new(mid_stream::MidStream::new(cfg.mid_stream_after)));
    }
    if cfg.reset_after.is_some() {
        parts.push(Arc::new(reset::Reset::new(cfg.reset_after)));
    }
    Arc::new(CombinedFault {
        enabled: cfg.enabled,
        parts,
    })
}

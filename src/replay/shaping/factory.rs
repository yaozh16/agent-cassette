//! 整形器工厂：按配置选择实现。

use std::sync::Arc;

use super::config::ShapingConfig;
use super::direct::DirectShaper;
use super::model::ModelBasedShaper;
use super::recorded::RecordedShaper;
use super::shaper::LatencyShaper;

pub fn create_shaper(cfg: &ShapingConfig) -> Arc<dyn LatencyShaper> {
    match cfg.mode.as_str() {
        "model" => Arc::new(ModelBasedShaper::new(&cfg.model)),
        "recorded" => Arc::new(RecordedShaper),
        _ => Arc::new(DirectShaper::new(&cfg.direct)),
    }
}

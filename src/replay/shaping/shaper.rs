//! 整形器接口与输出契约：LatencyShaper / ResponsePlan。

use crate::common::contracts::script::ScriptNode;
use crate::replay::probe::ProbePlan;

use super::types::{ChunkTiming, ShapeContext};

/// 整形输出：响应计划（plan → execute 两段式）。
pub enum ResponsePlan {
    /// 静态时序：逐 chunk 延迟已定（direct / model / recorded）。
    Timed(Vec<ChunkTiming>),
    /// 探针：时序执行期经 ProbeClient 回调发现（async 仅测量 / sync 门控）。
    Probe(ProbePlan),
}

pub trait LatencyShaper: Send + Sync {
    fn plan(&self, node: &ScriptNode, ctx: &ShapeContext) -> ResponsePlan;
}

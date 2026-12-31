//! 整形数据类型：逐 chunk 时序与整形上下文。

/// 单个 chunk 的相对延迟计划。
#[derive(Debug, Clone)]
pub struct ChunkTiming {
    pub index: usize,
    pub delay_ms: u64,
}

/// 整形上下文：输入当前负载与逐流覆盖参数。
#[derive(Debug, Clone, Default)]
pub struct ShapeContext {
    pub concurrency: usize,
    pub prefix_len: usize,
    /// 逐流独立整形参数（FR-05：逐流独立），未设置时回落全局配置。
    pub ttft_override: Option<u32>,
    pub tpot_override: Option<u32>,
}

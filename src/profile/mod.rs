//! 磁带负载画像计算：磁带 LLM 节点 + AcTrail 行为 sidecar → 会话画像 JSON。
//!
//! 纯函数集合，不触碰 IO；`build_profile` 由控制面在请求时调用。
//! 时间轴约定：
//! - LLM 节点 `started_at_us`：epoch 微秒绝对时刻
//! - sidecar：`t0_us` 为 trace 首事件绝对时刻，spans 内为相对 t0 的偏移

mod build;
mod classify;
mod llm;
mod quantiles;
mod session;
mod timeline;
mod tool;

pub use build::build_profile;

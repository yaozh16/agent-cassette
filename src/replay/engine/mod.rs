//! 回放编排的公开入口，具体实现保持模块内部可见。
mod dispatch;
mod instance;
mod locked;
mod stream;

pub use instance::ReplayEngine;
pub(crate) use stream::script_chunk_event;
pub use stream::CountedStream;

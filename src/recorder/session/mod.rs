//! 会话录制（逐 chunk 时间戳）。

pub mod config;
mod interface;
pub mod recorder;

pub use interface::SessionRecording;
pub use recorder::*;

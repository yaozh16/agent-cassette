//! 全量打点导出器。

use crate::common::contracts::telemetry::event::TelemetryEvent;

pub mod buffer;
pub mod clock;
pub mod config;
pub mod correlate;
pub mod export;
mod factory;
pub mod ingest;

pub use buffer::*;
pub use clock::*;
pub use config::*;
pub use correlate::*;
pub use export::*;
pub use factory::*;
pub use ingest::*;

pub type TelemetryEventBatch = Vec<TelemetryEvent>;

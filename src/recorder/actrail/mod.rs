//! AcTrail 集成模块：录制后推送 LLM 请求（exporter）与行为捕获
//! （client / capture，从 actrailweb 拉取 trace 归档磁带 sidecar）。

pub mod capture;
pub mod classify;
pub mod client;
pub mod config;
pub mod exporter;
pub mod trace;

pub use capture::capture_sidecar;
pub use client::ActrailWebClient;
pub use config::{ActrailCaptureConfig, ActrailConfig};
pub use exporter::{ActrailExporter, ResponseUsage, RESPONSE_USAGE_KEY};

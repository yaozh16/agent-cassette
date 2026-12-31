//! VCR：通用 HTTP 外部服务的透明录放（Host 头 MITM 分发）。
//!
//! 与 LLM 磁带同构的"指纹 → 响应"查找表，扩展到任意明文 HTTP 上游：
//! - 录制：按 `[vcr.upstreams.<host>]` 注册表匹配 Host 头，转发到真实 origin 并抄录
//!   响应（请求体只入指纹不入带，避免敏感 payload 落盘）。
//! - 回放：指纹查带合成 status/headers/body，上游完全离线。
//!
//! 首版边界：仅明文 HTTP（TLS MITM 需证书链，延后）；body 整体缓冲（chunked
//! 时序回放延后）；指纹为精确匹配（前缀/归一化匹配延后）。

pub mod config;
pub mod fingerprint;
pub mod middleware;
pub mod model;
pub mod service;
pub mod store;

pub use config::{VcrConfig, VcrMode, VcrPolicy, VcrUpstreamConfig};
pub use service::VcrService;

//! 统一接入网关。

pub mod auth;
pub mod config;
pub mod control;
pub mod protocol;
pub mod router;
mod routes;
mod server;
pub mod telemetry;
pub mod transport;

pub use config::GatewayConfig;
pub use router::{BackendContext, BackendStream, GroupEntry, GroupRouter, LlmBackend};
pub use server::{Gateway, GatewayServer};

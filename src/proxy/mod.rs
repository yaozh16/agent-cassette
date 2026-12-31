//! 真实转发服务。

pub mod account;
pub mod config;
pub mod forward;
pub mod governance;
pub mod provider;
mod service;
pub mod telemetry;
pub mod trajectory;

pub use account::AccountManager;
pub use config::ProxyConfig;
pub use forward::ForwardStream;
pub use governance::Governance;
pub use provider::{ProviderAdapter, ProviderStream};
pub use service::{create_proxy, Proxy};
pub use trajectory::TrajectoryObserver;

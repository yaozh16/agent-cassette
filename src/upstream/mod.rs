//! Runtime upstream registration and resolution.

mod model;
mod probe;
mod service;
mod storage;

pub use model::*;
pub use service::{create_upstream_service, UpstreamService};

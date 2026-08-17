//! 鉴权与账户级限流。

use std::sync::Arc;

use axum::http::HeaderMap;

use crate::common::helpers::error::Result;

pub mod config;
pub mod limiter;

pub use config::*;

pub trait Auth: Send + Sync {
    fn check(&self, headers: &HeaderMap) -> Result<()>;
}

/// 初版无鉴权（接入治理由 UC-13 扩展）。
pub struct NoopAuth;

impl Auth for NoopAuth {
    fn check(&self, _headers: &HeaderMap) -> Result<()> {
        Ok(())
    }
}

pub fn create_auth(cfg: &AuthConfig) -> Arc<dyn Auth> {
    let _ = cfg;
    Arc::new(NoopAuth)
}

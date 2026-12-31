//! 录制与主动执行共同使用的真实调用端口。
use crate::common::helpers::error::Result;
use axum::body::Bytes;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
pub(crate) type Headers = std::collections::BTreeMap<String, String>;
pub(crate) type Stream = BoxStream<'static, Result<Bytes>>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Request {
    pub method: String,
    pub path: String,
    pub user: Option<String>,
    pub headers: Headers,
    pub body: String,
}
pub(crate) struct Response {
    pub status: u16,
    pub headers: Headers,
    pub stream: Stream,
}
#[async_trait::async_trait]
pub(crate) trait Execution: Send + Sync {
    async fn execute(&self, req: &Request) -> Result<Response>;
}

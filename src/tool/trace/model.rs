//! 调用开始、响应头、响应片段和结束时间均使用单调时钟偏移。
use super::super::contracts::{Headers, Request};
use serde::{Deserialize, Serialize};
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Call {
    pub sequence: u64,
    pub start_us: u64,
    pub request: Request,
    pub status: u16,
    pub headers: Headers,
    pub headers_us: u64,
    pub chunks: Vec<Chunk>,
    pub end_us: u64,
}
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Chunk {
    pub offset_us: u64,
    pub data: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub id: uuid::Uuid,
    pub started_at_us: u64,
    pub calls: u64,
    pub complete: bool,
}

use async_trait::async_trait;
use tokio::sync::watch;

use crate::common::helpers::error::Result;

use super::config::ProbeConfig;

/// 探针句柄：真实转发的时序信号，在执行期发现。
#[derive(Clone)]
pub struct ProbeHandle {
    /// t1：转发请求发出时间（us）。
    pub sent_us: u64,
    /// t2：真实首包到达时间（us），到达前为 None。
    pub first_byte: watch::Receiver<Option<u64>>,
    /// t2_end：真实流尾时间（us），结束前为 None。
    pub stream_end: watch::Receiver<Option<u64>>,
}

/// 探针回调端口：replay 定义，proxy 实现。
/// 入参 body 已由 replay 侧裁剪（max_tokens / 剥 tools）。
#[async_trait]
pub trait ProbeClient: Send + Sync {
    async fn probe(
        &self,
        session_id: &str,
        request_id: &str,
        group: &str,
        body: serde_json::Value,
        spec: &ProbeConfig,
    ) -> Result<ProbeHandle>;
}

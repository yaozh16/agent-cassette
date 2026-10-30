//! actrailweb REST 客户端：按名称检索 trace 并拉取详情。

use crate::common::helpers::error::{Error, Result};

use super::config::ActrailCaptureConfig;
use super::trace::{TraceDetail, TraceListResponse, TraceSummary};

#[derive(Debug, Clone)]
pub struct ActrailWebClient {
    api_url: String,
    client: reqwest::Client,
}

impl ActrailWebClient {
    pub fn new(config: &ActrailCaptureConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(config.timeout_ms.max(1)))
            .build()
            .unwrap_or_default();
        Self {
            api_url: config.api_url.trim_end_matches('/').to_string(),
            client,
        }
    }

    pub fn configured(&self) -> bool {
        !self.api_url.is_empty()
    }

    /// 按名称取最新已落定 trace（state != Running，id 最大者）。
    pub async fn find_trace_by_name(&self, name: &str) -> Result<Option<TraceSummary>> {
        let url = format!("{}/api/traces", self.api_url);
        let response = self
            .client
            .get(url)
            .query(&[("name", name)])
            .send()
            .await
            .map_err(request_error)?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Internal(format!("actrailweb list traces: {status}")));
        }
        let list: TraceListResponse = response.json().await.map_err(request_error)?;
        Ok(list
            .traces
            .into_iter()
            .filter(|trace| trace.name == name && trace.state != "Running")
            .max_by_key(|trace| trace.id))
    }

    pub async fn trace_detail(&self, id: u64) -> Result<TraceDetail> {
        let url = format!("{}/api/traces/{id}", self.api_url);
        let response = self.client.get(url).send().await.map_err(request_error)?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Internal(format!("actrailweb trace {id}: {status}")));
        }
        Ok(response.json().await.map_err(request_error)?)
    }
}

fn request_error(error: reqwest::Error) -> Error {
    Error::Internal(format!("actrailweb request: {error}"))
}

//! Actrail 导出配置：receiver 地址与 comparison metadata 默认值。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::{Error, Result};

const DEFAULT_ENDPOINT_KEY: &str = "llm-primary";
const DEFAULT_SOURCE: &str = "agent-cassette";

/// 录制成功后是否把原始请求直推 actrail-kv receiver。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActrailConfig {
    #[serde(default)]
    pub enabled: bool,
    /// actrail-kv-receiver 的 base URL，例如 http://127.0.0.1:8089。
    #[serde(default)]
    pub receiver_url: String,
    #[serde(default = "default_endpoint_key")]
    pub endpoint_key: String,
    #[serde(default)]
    pub agent_key: Option<String>,
    #[serde(default)]
    pub model_deployment_key: Option<String>,
    /// 会话来源：none=不发；recorder=发送当前录制 session id（客户端 x-session-id 优先）。
    #[serde(default = "default_session_source")]
    pub session_source: String,
    #[serde(default = "default_source")]
    pub source: String,
    /// 行为捕获（拉方向）：从 actrailweb REST API 拉取 trace 并归档磁带 sidecar。
    #[serde(default)]
    pub capture: ActrailCaptureConfig,
}

/// actrailweb 行为捕获配置：API 地址与请求时限。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActrailCaptureConfig {
    /// actrailweb REST API base URL（例如 http://172.18.0.1:18080）；
    /// 留空表示未部署，捕获端点返回不可用。
    #[serde(default)]
    pub api_url: String,
    /// 单请求超时（毫秒）。
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

impl Default for ActrailCaptureConfig {
    fn default() -> Self {
        Self {
            api_url: String::new(),
            timeout_ms: default_timeout_ms(),
        }
    }
}

impl ActrailCaptureConfig {
    pub fn configured(&self) -> bool {
        !self.api_url.trim().is_empty()
    }
}

fn default_timeout_ms() -> u64 {
    5000
}

const DEFAULT_SESSION_SOURCE: &str = "none";

impl Default for ActrailConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            receiver_url: String::new(),
            endpoint_key: default_endpoint_key(),
            agent_key: None,
            model_deployment_key: None,
            session_source: default_session_source(),
            source: default_source(),
            capture: ActrailCaptureConfig::default(),
        }
    }
}

impl ActrailConfig {
    /// 启用时必须给出可用的 receiver URL。
    pub fn validate(&self) -> Result<()> {
        if self.enabled
            && (self.receiver_url.trim().is_empty() || self.endpoint_key.trim().is_empty())
        {
            return Err(Error::Invalid(
                "recorder.actrail.enabled requires receiver_url and endpoint_key".into(),
            ));
        }
        if !matches!(self.session_source.as_str(), "none" | "recorder") {
            return Err(Error::Invalid(
                "recorder.actrail.session_source must be none or recorder".into(),
            ));
        }
        Ok(())
    }
}

fn default_endpoint_key() -> String {
    DEFAULT_ENDPOINT_KEY.to_owned()
}

fn default_source() -> String {
    DEFAULT_SOURCE.to_owned()
}

fn default_session_source() -> String {
    DEFAULT_SESSION_SOURCE.to_owned()
}

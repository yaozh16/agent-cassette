//! Configuration fields and generated documentation for vcr.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::helpers::error::{Error, Result};

/// VCR 运行模式：record（转发并抄录）/ replay（指纹查带回放）。
/// 透明 MITM 形态下 URL 不承载 mode/session（区别于 LLM 的 /mode/record/sessions/...），
/// 因此运行时经 `/internal/vcr/policy` 切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum VcrMode {
    Record,
    Replay,
}

impl VcrMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::Replay => "replay",
        }
    }
}

impl std::fmt::Display for VcrMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 按 Host 头匹配的上游注册项：key 为 hostname（客户端请求的 Host，不含 scheme）。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VcrUpstreamConfig {
    /// Recording upstream base URL, including http:// or https:// and an optional port.
    pub origin: String,
    /// Request headers omitted from stored tapes. These headers are still forwarded to the upstream. An empty list retains all headers.
    #[serde(default = "default_drop_request_headers")]
    pub drop_request_headers: Vec<String>,
}

fn default_drop_request_headers() -> Vec<String> {
    vec!["authorization".to_string()]
}

#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VcrConfig {
    /// HTTP tape directory, relative to operation_directory.root.
    #[serde(default = "default_root")]
    pub root: String,
    /// Startup mode: record = forward requests and record traffic, replay = serve matching tape entries. Change at runtime through /internal/vcr/policy.
    #[serde(default = "default_mode")]
    pub mode: VcrMode,
    /// Default tape session name. An empty value requires setting a session through the runtime policy before handling VCR traffic.
    #[serde(default)]
    pub session: String,
    /// Maximum buffered request or response body size in bytes.
    #[serde(default = "default_max_body_bytes")]
    pub max_body_bytes: usize,
    /// Recording upstream timeout in milliseconds. Failures and timeouts are stored as reproducible responses. Set below the client timeout so recording can finish before the client disconnects.
    #[serde(default = "default_origin_timeout_ms")]
    pub origin_timeout_ms: u64,
    /// Upstream registry keyed by request Host without a URL scheme. An empty table disables VCR interception.
    #[serde(default)]
    pub upstreams: HashMap<String, VcrUpstreamConfig>,
}

fn default_root() -> String {
    "data/vcr".to_string()
}

fn default_mode() -> VcrMode {
    VcrMode::Replay
}

fn default_max_body_bytes() -> usize {
    16 * 1024 * 1024
}

fn default_origin_timeout_ms() -> u64 {
    15_000
}

impl Default for VcrConfig {
    fn default() -> Self {
        Self {
            root: default_root(),
            mode: default_mode(),
            session: String::new(),
            max_body_bytes: default_max_body_bytes(),
            origin_timeout_ms: default_origin_timeout_ms(),
            upstreams: HashMap::new(),
        }
    }
}

impl crate::common::config::Config for VcrConfig {
    fn summary() -> &'static str {
        "VCR: transparent record/replay for arbitrary HTTP upstreams (Host-header dispatch)"
    }

    fn validate(&self) -> Result<()> {
        if self.root.trim().is_empty() {
            return Err(Error::Invalid("vcr.root must not be empty".into()));
        }
        for (host, upstream) in &self.upstreams {
            crate::common::helpers::validate_id(host).map_err(|error| {
                Error::Invalid(format!("invalid vcr upstream host {host:?}: {error}"))
            })?;
            if !upstream.origin.starts_with("http://") && !upstream.origin.starts_with("https://") {
                return Err(Error::Invalid(format!(
                    "vcr upstream {host}: origin must be http:// or https://, got {:?}",
                    upstream.origin
                )));
            }
        }
        Ok(())
    }
}

/// 运行时策略（经 `/internal/vcr/policy` 读写；落点仅内存，随 [vcr] 初值启动）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VcrPolicy {
    pub mode: VcrMode,
    pub session: String,
}

impl VcrPolicy {
    pub fn validate(&self) -> Result<()> {
        if self.session.trim().is_empty() {
            return Err(Error::Invalid(
                "vcr policy session must not be empty".into(),
            ));
        }
        crate::common::helpers::validate_id(&self.session)
            .map_err(|error| Error::Invalid(format!("invalid vcr session: {error}")))
    }
}

impl toml_config_fill::ConfigField for VcrMode {
    type Overrides = Self;
}

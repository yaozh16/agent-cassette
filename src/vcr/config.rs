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
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VcrUpstreamConfig {
    /// 录制时转发目标（明文 http://host[:port]；TLS MITM 延后）。
    pub origin: String,
    /// 不入带的请求头（转发仍然携带，仅磁带脱敏）。
    #[serde(default = "default_drop_request_headers")]
    pub drop_request_headers: Vec<String>,
}

fn default_drop_request_headers() -> Vec<String> {
    vec!["authorization".to_string()]
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VcrConfig {
    /// VCR 磁带根目录（与 script_store.root 同约定，相对运行目录）。
    #[serde(default = "default_root")]
    pub root: String,
    /// 启动默认模式；运行时经 `/internal/vcr/policy` 切换。
    #[serde(default = "default_mode")]
    pub mode: VcrMode,
    /// 默认会话（磁带名）。
    #[serde(default)]
    pub session: String,
    /// 请求/响应体缓冲上限（字节）。
    #[serde(default = "default_max_body_bytes")]
    pub max_body_bytes: usize,
    /// 录制转发 origin 的超时（毫秒）。超时/失败合成固定体条目落带，
    /// 保证回放对失败本身逐字节复现（必须小于 agent 客户端自身的 fetch 超时，
    /// 否则客户端先断、条目不落盘，回放必然分叉）。
    #[serde(default = "default_origin_timeout_ms")]
    pub origin_timeout_ms: u64,
    /// Host → 上游注册表；为空时 VCR 不拦截任何流量。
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

    fn example() -> &'static str {
        "[vcr]\nmode = \"replay\"\n[vcr.upstreams.\"api.example.com\"]\norigin = \"http://real-upstream:9090\""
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

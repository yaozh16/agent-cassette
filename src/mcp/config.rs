//! MCP 网关配置：磁带根目录与回放时延策略。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::config::Config;
use crate::common::helpers::error::Result;

/// MCP 网关：stdio JSON-RPC 录制 / 回放平面。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpConfig {
    /// MCP 磁带根目录（root 相对运行目录）。
    #[serde(default = "default_root")]
    pub root: String,
    /// 回放时延：recorded = 按录制时长回放；instant = 立即返回。
    #[serde(default = "default_replay_timing")]
    pub replay_timing: String,
}

const DEFAULT_ROOT: &str = "data/mcp";

fn default_root() -> String {
    DEFAULT_ROOT.to_owned()
}

fn default_replay_timing() -> String {
    "recorded".to_string()
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            root: default_root(),
            replay_timing: default_replay_timing(),
        }
    }
}

impl Config for McpConfig {
    fn summary() -> &'static str {
        "MCP stdio 网关：录制直通观测 + 回放内容寻址"
    }

    fn example() -> &'static str {
        "[mcp]\nroot = \"data/mcp\"\nreplay_timing = \"recorded\""
    }

    fn validate(&self) -> Result<()> {
        if self.root.trim().is_empty() {
            return Err(crate::common::helpers::error::Error::Invalid(
                "mcp.root must not be empty".into(),
            ));
        }
        if !matches!(self.replay_timing.as_str(), "recorded" | "instant") {
            return Err(crate::common::helpers::error::Error::Invalid(
                "mcp.replay_timing must be recorded or instant".into(),
            ));
        }
        Ok(())
    }
}

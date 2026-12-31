//! stdio JSON-RPC 2.0 帧：shim 上报的最小观测单元。

use serde::{Deserialize, Serialize};

/// 帧方向：c2s = agent→MCP server（请求/通知），s2c = server→agent（响应/通知）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameDirection {
    C2s,
    S2c,
}

/// shim 观测到的一行 stdio JSON-RPC（原始字节逐字保留）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpFrame {
    pub direction: FrameDirection,
    /// 原始 JSON-RPC 报文（逐字，未经改写）。
    pub line: String,
    /// 观测时刻（epoch 微秒，shim 时钟）。
    pub observed_at_us: u64,
}

/// `POST /internal/mcp/sessions/{id}/frames` 的上报载荷。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpFrameBatch {
    pub frames: Vec<McpFrame>,
}

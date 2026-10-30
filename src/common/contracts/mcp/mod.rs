//! MCP 网关契约：stdio JSON-RPC 帧与磁带调用记录的数据形状。

pub mod call;
pub mod frame;

pub use call::*;
pub use frame::*;

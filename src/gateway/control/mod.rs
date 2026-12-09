//! 控制面 REST API。

pub mod actrail;
pub mod api;
pub mod config;
pub mod mcp;

pub use actrail::*;
pub use api::*;
pub use mcp::*;

mod observation;
pub use observation::{get_group_script_detail, get_sessions, get_telemetry};

mod resources;
mod settings;
pub use resources::*;
pub use settings::*;

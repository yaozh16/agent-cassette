mod record;
mod registration;
mod registry;

pub use registration::AgentRegistration;
pub use registry::{discover_agent_endpoint, register_agent_endpoint};

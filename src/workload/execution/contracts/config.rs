use serde::{Deserialize, Serialize};
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Sandbox {
    pub cpus: u32,
    pub memory_gib: f64,
}
impl Default for Sandbox {
    fn default() -> Self {
        Self {
            cpus: 2,
            memory_gib: 4.,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct ReplayOptions {
    pub mode: String,
    pub delay_scale: f64,
    pub command_timeout_sec: f64,
    pub command_timeout_continue: bool,
    pub stop_on_error: bool,
    pub setup_command: Option<String>,
    pub sandbox_timeout_sec: u64,
    pub request_timeout_sec: u64,
    pub create_retries: usize,
    pub resume_retries: usize,
    pub user: String,
}
impl Default for ReplayOptions {
    fn default() -> Self {
        Self {
            mode: "continuous".into(),
            delay_scale: 0.1,
            command_timeout_sec: 1800.,
            command_timeout_continue: false,
            stop_on_error: false,
            setup_command: None,
            sandbox_timeout_sec: 86400,
            request_timeout_sec: 120,
            create_retries: 1,
            resume_retries: 2,
            user: "root".into(),
        }
    }
}

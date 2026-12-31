//! The scenario passes its support section directly to this process.
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Config {
    pub host: String,
    pub port: u16,
    pub template: String,
    pub cpus: u32,
    pub memory_mib: u64,
}

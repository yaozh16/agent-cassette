//! Standalone AgentENV simulator for workload benchmarks.
mod config;
mod process;
mod sandbox;
mod server;

use config::Config;
use tokio::signal::unix::{signal, SignalKind};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config: Config = serde_json::from_str(&std::env::args().nth(1).unwrap())?;
    // The runner cancels the active job before terminating the simulator.
    let _interrupt = signal(SignalKind::interrupt())?;
    server::serve(config).await?;
    Ok(())
}

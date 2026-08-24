use std::sync::Arc;

use async_trait::async_trait;

use crate::common::contracts::script::RequestHookMapping;
use crate::common::helpers::error::Result;
use crate::common::hook_execution::{create_hook_execution, HookExecution};

use super::ReplayHookConfig;

#[async_trait]
pub trait ReplayHookGate: Send + Sync {
    async fn execute(&self, mapping: Option<&RequestHookMapping>) -> Result<()>;
}

struct DefaultReplayHookGate {
    execution: Arc<dyn HookExecution>,
}

#[async_trait]
impl ReplayHookGate for DefaultReplayHookGate {
    async fn execute(&self, mapping: Option<&RequestHookMapping>) -> Result<()> {
        if let Some(mapping) = mapping {
            self.execution.execute(&mapping.0).await?;
        }
        Ok(())
    }
}

pub fn create_replay_hook_gate(config: &ReplayHookConfig) -> Arc<dyn ReplayHookGate> {
    Arc::new(DefaultReplayHookGate {
        execution: create_hook_execution(&config.execution),
    })
}

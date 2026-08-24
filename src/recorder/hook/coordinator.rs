use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::common::contracts::hook::{HookOperation, HookPlan, HookPlanDraft};
use crate::common::helpers::error::Result;
use crate::common::hook_execution::HookExecution;

use super::schedule::HookSchedule;

#[async_trait]
pub trait RecordingHook: Send + Sync {
    async fn before_request(&self, screenplay_id: &str) -> Result<Option<HookOperation>>;
}

pub trait HookPlanAdmin: Send + Sync {
    fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan>;
    fn get(&self, screenplay_id: &str) -> Result<HookPlan>;
    fn clear(&self, screenplay_id: &str) -> Result<()>;
}

pub(in crate::recorder) struct RecorderHookCoordinator {
    schedule: HookSchedule,
    execution: Arc<dyn HookExecution>,
    request_gates: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl RecorderHookCoordinator {
    pub fn new(schedule: HookSchedule, execution: Arc<dyn HookExecution>) -> Self {
        Self {
            schedule,
            execution,
            request_gates: Mutex::new(HashMap::new()),
        }
    }

    fn request_gate(&self, screenplay_id: &str) -> Result<Arc<tokio::sync::Mutex<()>>> {
        let mut gates = self.request_gates.lock().map_err(|_| {
            crate::common::helpers::error::Error::Internal(
                "recording hook request gates lock poisoned".to_string(),
            )
        })?;
        Ok(Arc::clone(
            gates
                .entry(screenplay_id.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        ))
    }
}

#[async_trait]
impl RecordingHook for RecorderHookCoordinator {
    async fn before_request(&self, screenplay_id: &str) -> Result<Option<HookOperation>> {
        let gate = self.request_gate(screenplay_id)?;
        let _guard = gate.lock().await;
        let operation = self.schedule.advance_and_take(screenplay_id)?;
        if let Some(operation) = operation.as_ref() {
            self.execution.execute(operation).await?;
        }
        Ok(operation)
    }
}

impl HookPlanAdmin for RecorderHookCoordinator {
    fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan> {
        for entry in &draft.entries {
            self.execution.validate(&entry.operation)?;
        }
        self.schedule.publish(screenplay_id, draft)
    }

    fn get(&self, screenplay_id: &str) -> Result<HookPlan> {
        self.schedule.get(screenplay_id)
    }

    fn clear(&self, screenplay_id: &str) -> Result<()> {
        self.schedule.clear(screenplay_id)
    }
}

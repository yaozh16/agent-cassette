use std::sync::Arc;

use crate::common::contracts::hook::{HookOperation, HookPlan, HookPlanDraft};
use crate::common::helpers::error::Result;

use super::store::ScheduledHookStore;

pub(in crate::recorder) struct HookSchedule {
    store: Arc<dyn ScheduledHookStore>,
}

impl HookSchedule {
    pub fn new(store: Arc<dyn ScheduledHookStore>) -> Self {
        Self { store }
    }

    pub fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan> {
        self.store.publish(screenplay_id, draft)
    }

    pub fn get(&self, screenplay_id: &str) -> Result<HookPlan> {
        self.store.get(screenplay_id)
    }

    pub fn clear(&self, screenplay_id: &str) -> Result<()> {
        self.store.clear(screenplay_id)
    }

    pub fn advance_and_take(&self, screenplay_id: &str) -> Result<Option<HookOperation>> {
        self.store.advance_and_take(screenplay_id)
    }
}

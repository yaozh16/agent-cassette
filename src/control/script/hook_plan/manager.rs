use std::sync::Arc;

use crate::common::contracts::hook::{HookPlan, HookPlanDraft};
use crate::common::helpers::error::Result;
use crate::recorder::HookPlanAdmin;

pub struct HookPlanControl {
    admin: Arc<dyn HookPlanAdmin>,
}

impl HookPlanControl {
    pub fn new(admin: Arc<dyn HookPlanAdmin>) -> Self {
        Self { admin }
    }

    pub fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan> {
        self.admin.publish(screenplay_id, draft)
    }

    pub fn get(&self, screenplay_id: &str) -> Result<HookPlan> {
        self.admin.get(screenplay_id)
    }

    pub fn clear(&self, screenplay_id: &str) -> Result<()> {
        self.admin.clear(screenplay_id)
    }
}

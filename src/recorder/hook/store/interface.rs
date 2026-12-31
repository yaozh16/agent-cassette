use crate::common::contracts::hook::{HookOperation, HookPlan, HookPlanDraft};
use crate::common::helpers::error::Result;

pub trait ScheduledHookStore: Send + Sync {
    fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan>;
    fn get(&self, screenplay_id: &str) -> Result<HookPlan>;
    fn clear(&self, screenplay_id: &str) -> Result<()>;
    fn advance_and_take(&self, screenplay_id: &str) -> Result<Option<HookOperation>>;
}

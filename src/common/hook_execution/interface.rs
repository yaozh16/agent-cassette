use async_trait::async_trait;

use crate::common::contracts::hook::HookOperation;
use crate::common::helpers::error::Result;

#[async_trait]
pub trait HookExecution: Send + Sync {
    fn validate(&self, operation: &HookOperation) -> Result<()>;
    async fn execute(&self, operation: &HookOperation) -> Result<()>;
}

#[async_trait]
pub(crate) trait HookExecutor: Send + Sync {
    fn kind(&self) -> &'static str;
    fn validate(&self, operation: &HookOperation) -> Result<()>;
    async fn execute(&self, operation: &HookOperation) -> Result<()>;
}

use async_trait::async_trait;

use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

use super::Trajectory;

#[async_trait]
pub trait SessionRecording: Send + Sync {
    async fn record_trajectory(&self, trajectory: Trajectory) -> Result<Script>;
}

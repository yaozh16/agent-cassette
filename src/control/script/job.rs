use crate::common::helpers::error::Result;

/// 录制任务编排（初版占位，录制由 proxy 录制模式触发）。
pub trait RecordJob: Send + Sync {
    fn start(&self, session_id: &str) -> Result<()>;
}

pub struct NoopRecordJob;

impl RecordJob for NoopRecordJob {
    fn start(&self, _session_id: &str) -> Result<()> {
        Ok(())
    }
}

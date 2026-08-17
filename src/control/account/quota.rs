use crate::common::helpers::error::Result;

pub trait QuotaManager: Send + Sync {
    fn check(&self, account: &str) -> Result<()>;
}

pub struct NoopQuotaManager;

impl QuotaManager for NoopQuotaManager {
    fn check(&self, _account: &str) -> Result<()> {
        Ok(())
    }
}

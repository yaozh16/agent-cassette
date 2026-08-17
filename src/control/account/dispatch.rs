use crate::common::helpers::error::Result;

/// 账号池与治理策略下发（初版不启用，接口预留）。
pub trait Dispatcher: Send + Sync {
    fn dispatch(&self, account: &str) -> Result<()>;
}

pub struct NoopDispatcher;

impl Dispatcher for NoopDispatcher {
    fn dispatch(&self, _account: &str) -> Result<()> {
        Ok(())
    }
}

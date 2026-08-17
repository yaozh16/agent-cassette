use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;

use super::policy::RuntimePolicy;

pub trait Dispatcher: Send + Sync {
    fn dispatch(&self, policy: &RuntimePolicy) -> Result<()>;
}

/// 将策略写入共享句柄，数据面（gateway 路由 / replay）按需读取。
pub struct SharedHandleDispatcher {
    handle: Arc<RwLock<RuntimePolicy>>,
}

impl SharedHandleDispatcher {
    pub fn new(handle: Arc<RwLock<RuntimePolicy>>) -> Self {
        Self { handle }
    }
}

impl Dispatcher for SharedHandleDispatcher {
    fn dispatch(&self, policy: &RuntimePolicy) -> Result<()> {
        *self.handle.write().map_err(|_| {
            crate::common::helpers::error::Error::Internal("policy dispatch lock poisoned".into())
        })? = policy.clone();
        Ok(())
    }
}

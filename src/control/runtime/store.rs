use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;

use super::policy::RuntimePolicy;

pub trait PolicyStore: Send + Sync {
    fn load(&self) -> Result<RuntimePolicy>;
    fn save(&self, policy: &RuntimePolicy) -> Result<()>;
}

/// 内存策略存储：直接读写共享句柄，供 gateway/replay 即时读取。
pub struct MemoryPolicyStore {
    handle: Arc<RwLock<RuntimePolicy>>,
}

impl MemoryPolicyStore {
    pub fn new(handle: Arc<RwLock<RuntimePolicy>>) -> Self {
        Self { handle }
    }
}

impl PolicyStore for MemoryPolicyStore {
    fn load(&self) -> Result<RuntimePolicy> {
        Ok(self.handle.read().map_err(lock_err)?.clone())
    }

    fn save(&self, policy: &RuntimePolicy) -> Result<()> {
        *self.handle.write().map_err(lock_err)? = policy.clone();
        Ok(())
    }
}

fn lock_err<E>(_e: E) -> crate::common::helpers::error::Error {
    crate::common::helpers::error::Error::Internal("policy store lock poisoned".into())
}

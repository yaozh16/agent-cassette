use std::sync::Arc;

use crate::common::helpers::error::Result;

use super::config::RuntimeControlConfig;
use super::dispatch::Dispatcher;
use super::policy::RuntimePolicy;
use super::store::PolicyStore;

pub struct RuntimeControl {
    store: Arc<dyn PolicyStore>,
    dispatcher: Arc<dyn Dispatcher>,
}

impl RuntimeControl {
    pub fn get_policy(&self) -> Result<RuntimePolicy> {
        self.store.load()
    }

    pub fn set_policy(&self, policy: RuntimePolicy) -> Result<()> {
        self.store.save(&policy)?;
        self.dispatcher.dispatch(&policy)
    }
}

pub fn create_runtime_control(
    _cfg: &RuntimeControlConfig,
    handle: Arc<std::sync::RwLock<RuntimePolicy>>,
) -> Arc<RuntimeControl> {
    Arc::new(RuntimeControl {
        store: Arc::new(super::store::MemoryPolicyStore::new(handle.clone())),
        dispatcher: Arc::new(super::dispatch::SharedHandleDispatcher::new(handle)),
    })
}

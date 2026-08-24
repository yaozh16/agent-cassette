use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::common::contracts::hook::{HookPlan, HookPlanDraft};
use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::Result;
use crate::script_store::ScriptStore;

use super::config::ScriptControlConfig;
use super::hook_plan::HookPlanControl;
use super::store::StoreAccess;

pub struct ScriptControl {
    store: StoreAccess,
    /// 服务组仓库注册表（组 id → 组 store）：删除剧本时级联清理组内副本。
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    hook_plans: HookPlanControl,
}

impl ScriptControl {
    pub fn list_scripts(&self) -> Result<Vec<ScriptMeta>> {
        self.store.list()
    }

    pub fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.store.get(id, version)
    }

    /// 删除剧本：移除全局仓库全部版本，并级联删除所有服务组中的同名副本。
    pub fn delete_script(&self, id: &str) -> Result<()> {
        self.store.store().delete_script(id)?;
        let groups = self.group_stores.read().map_err(|_| {
            crate::common::helpers::error::Error::Internal("group stores lock poisoned".into())
        })?;
        for store in groups.values() {
            store.delete_script(id)?;
        }
        Ok(())
    }

    pub fn import_script(&self, mut script: Script) -> Result<Script> {
        script.meta.version =
            super::version::next_version(&script.meta.id, self.store.store().as_ref())?;
        self.store.put(script.clone())?;
        Ok(script)
    }

    pub fn export_script(&self, id: &str, provider: &str) -> Result<serde_json::Value> {
        let script = self.store.get(id, None)?;
        crate::recorder::format::to_json(&script, provider)
    }

    pub fn import_script_json(&self, value: &serde_json::Value, provider: &str) -> Result<Script> {
        let script = crate::recorder::format::from_json(value, provider)?;
        self.import_script(script)
    }

    pub fn publish_hook_plan(&self, id: &str, draft: HookPlanDraft) -> Result<HookPlan> {
        self.hook_plans.publish(id, draft)
    }

    pub fn get_hook_plan(&self, id: &str) -> Result<HookPlan> {
        self.hook_plans.get(id)
    }

    pub fn clear_hook_plan(&self, id: &str) -> Result<()> {
        self.hook_plans.clear(id)
    }
}

pub fn create_script_control(
    _cfg: &ScriptControlConfig,
    store: Arc<dyn ScriptStore>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    hook_plan_admin: Arc<dyn crate::recorder::HookPlanAdmin>,
) -> Arc<ScriptControl> {
    Arc::new(ScriptControl {
        store: StoreAccess::new(store),
        group_stores,
        hook_plans: HookPlanControl::new(hook_plan_admin),
    })
}

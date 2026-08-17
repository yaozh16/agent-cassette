use std::sync::Arc;

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::Result;
use crate::script_store::ScriptStore;

use super::config::ScriptControlConfig;
use super::store::StoreAccess;

pub struct ScriptControl {
    store: StoreAccess,
}

impl ScriptControl {
    pub fn list_scripts(&self) -> Result<Vec<ScriptMeta>> {
        self.store.list()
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
}

pub fn create_script_control(
    _cfg: &ScriptControlConfig,
    store: Arc<dyn ScriptStore>,
) -> Arc<ScriptControl> {
    Arc::new(ScriptControl {
        store: StoreAccess::new(store),
    })
}

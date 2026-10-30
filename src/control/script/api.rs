use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::common::contracts::hook::{HookPlan, HookPlanDraft};
use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::{Error, Result};
use crate::common::helpers::time::{Clock, SystemClock};
use crate::common::telemetry::sink::TelemetrySink;
use crate::script_store::{ScriptHealth, ScriptSnapshot, ScriptStore, ScriptUpdateSink};

use super::config::ScriptControlConfig;
use super::hook_plan::HookPlanControl;
use super::store::StoreAccess;
use super::validate::validate_script;

pub struct ScriptControl {
    store: StoreAccess,
    /// 服务组仓库注册表（组 id → 组 store）：删除剧本时级联清理组内副本。
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    hook_plans: HookPlanControl,
    sink: Option<Arc<dyn TelemetrySink>>,
    update_sink: Option<Arc<dyn ScriptUpdateSink>>,
}

impl ScriptControl {
    pub fn list_scripts(&self) -> Result<Vec<ScriptMeta>> {
        self.store.list()
    }

    pub fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.store.get(id, version)
    }

    /// 单剧本健康状态：严格读取当前最新版本，缺失 / 损毁均有明确状态。
    pub fn health(&self, id: &str) -> Result<ScriptHealth> {
        self.store.store().script_health(id)
    }

    pub fn get_script_snapshot(&self, id: &str) -> Result<ScriptSnapshot> {
        self.store.store().get_script_snapshot(id)
    }

    pub fn put_sidecar(&self, id: &str, name: &str, value: &serde_json::Value) -> Result<()> {
        self.store.store().put_sidecar(id, name, value)
    }

    pub fn get_sidecar(&self, id: &str, name: &str) -> Result<Option<serde_json::Value>> {
        self.store.store().get_sidecar(id, name)
    }

    pub fn health_scan(&self) -> Result<Vec<ScriptHealth>> {
        self.store.store().health_scan()
    }

    /// 编辑入口：当前缺失或损毁时禁止修改；校验通过后原子写入并重读确认可加载。
    pub fn update_script(&self, id: &str, expected_revision: u64, script: Script) -> Result<u64> {
        let current = self
            .store
            .store()
            .get_script_snapshot(id)
            .map_err(|e| match e {
                Error::NotFound(_) => Error::NotFound(format!("script {id}")),
                other => Error::Conflict(other.to_string()),
            })?;
        validate_script(&script, id, current.script.meta.version)?;
        let updated = self
            .store
            .store()
            .replace_script(id, expected_revision, &script)?;
        if let Some(sink) = &self.update_sink {
            sink.on_script_updated(
                Some(Arc::new(current.script.clone())),
                Arc::new(updated.script.clone()),
            );
        }
        if let Some(sink) = &self.sink {
            sink.emit(crate::common::contracts::telemetry::event::TelemetryEvent {
                ts_us: SystemClock.now_us(),
                session_id: id.to_string(),
                request_id: uuid::Uuid::new_v4().to_string(),
                container: "script_control".to_string(),
                kind: "script_updated".to_string(),
                detail: serde_json::json!({
                    "script_id": id,
                    "version": script.meta.version,
                    "nodes": script.nodes.len(),
                    "source": "web_edit",
                }),
                group: "default".to_string(),
            });
        }
        Ok(updated.revision)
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
    cfg: &ScriptControlConfig,
    store: Arc<dyn ScriptStore>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    hook_plan_admin: Arc<dyn crate::recorder::HookPlanAdmin>,
) -> Arc<ScriptControl> {
    create_script_control_with_updates(cfg, store, group_stores, hook_plan_admin, None, None)
}

pub fn create_script_control_with_updates(
    _cfg: &ScriptControlConfig,
    store: Arc<dyn ScriptStore>,
    group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>>,
    hook_plan_admin: Arc<dyn crate::recorder::HookPlanAdmin>,
    sink: Option<Arc<dyn TelemetrySink>>,
    update_sink: Option<Arc<dyn ScriptUpdateSink>>,
) -> Arc<ScriptControl> {
    Arc::new(ScriptControl {
        store: StoreAccess::new(store),
        group_stores,
        hook_plans: HookPlanControl::new(hook_plan_admin),
        sink,
        update_sink,
    })
}

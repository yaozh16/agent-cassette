//! 服务组两级路由（M4）：group 解析 → mode 分发 → 后端。

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock, RwLock};

use crate::common::helpers::error::{Error, Result};
use crate::control::runtime::policy::RuntimePolicy;

use super::mode::LlmBackend;

/// 服务组条目：一个组 = 独立策略 + 回放后端 + 模式启用集合。
pub struct GroupEntry {
    pub id: String,
    pub policy: Arc<RwLock<RuntimePolicy>>,
    pub replay: Arc<dyn LlmBackend>,
    pub enabled_modes: RwLock<BTreeMap<String, bool>>,
    /// 惰性构建的混合整形后端（避免每请求 new）。
    pub mixed: OnceLock<Arc<dyn LlmBackend>>,
}

impl GroupEntry {
    pub fn mode_enabled(&self, mode: &str) -> bool {
        self.enabled_modes
            .read()
            .map(|m| m.get(mode).copied().unwrap_or(false))
            .unwrap_or(false)
    }

    pub fn mode_enable(&self) -> BTreeMap<String, bool> {
        self.enabled_modes
            .read()
            .map(|m| m.clone())
            .unwrap_or_default()
    }

    pub fn modes(&self) -> Vec<String> {
        let mut enabled: Vec<String> = self
            .enabled_modes
            .read()
            .map(|m| {
                m.iter()
                    .filter(|(_, on)| **on)
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default();
        enabled.sort();
        enabled
    }

    pub fn set_modes(&self, modes: BTreeMap<String, bool>) -> Result<()> {
        *self
            .enabled_modes
            .write()
            .map_err(|_| Error::Internal("group modes lock poisoned".into()))? = modes;
        Ok(())
    }
}

/// 服务组两级路由：路径携带组与模式，模式与组均未命中时回落默认组。
pub struct GroupRouter {
    default: Arc<GroupEntry>,
    groups: RwLock<HashMap<String, Arc<GroupEntry>>>,
    forward: Arc<dyn LlmBackend>,
}

impl GroupRouter {
    pub fn new(default: Arc<GroupEntry>, forward: Arc<dyn LlmBackend>) -> Self {
        Self {
            default,
            groups: RwLock::new(HashMap::new()),
            forward,
        }
    }

    pub fn default_entry(&self) -> Arc<GroupEntry> {
        Arc::clone(&self.default)
    }

    pub fn register(&self, entry: Arc<GroupEntry>) -> Result<()> {
        let mut groups = self
            .groups
            .write()
            .map_err(|_| Error::Internal("group router lock poisoned".into()))?;
        if groups.contains_key(&entry.id) {
            return Err(Error::Invalid(format!("group {} already exists", entry.id)));
        }
        groups.insert(entry.id.clone(), entry);
        Ok(())
    }

    pub fn unregister(&self, id: &str) -> Result<Arc<GroupEntry>> {
        self.groups
            .write()
            .map_err(|_| Error::Internal("group router lock poisoned".into()))?
            .remove(id)
            .ok_or_else(|| Error::NotFound(format!("group {id}")))
    }

    pub fn get(&self, id: &str) -> Option<Arc<GroupEntry>> {
        self.groups.read().ok().and_then(|g| g.get(id).cloned())
    }

    pub fn list(&self) -> Vec<Arc<GroupEntry>> {
        let mut entries = vec![Arc::clone(&self.default)];
        if let Ok(groups) = self.groups.read() {
            let mut rest: Vec<Arc<GroupEntry>> = groups.values().cloned().collect();
            rest.sort_by(|a, b| a.id.cmp(&b.id));
            entries.extend(rest);
        }
        entries
    }

    /// 按路径模式选择后端：record 复用 forward 后端（录制由请求级强制开启）。
    pub fn backend(&self, entry: &GroupEntry, mode: &str) -> Result<Arc<dyn LlmBackend>> {
        match mode {
            "forward" | "record" => Ok(Arc::clone(&self.forward)),
            "replay" | "replay-proxy" => Ok(Arc::clone(&entry.replay)),
            "mixed" => Ok(entry
                .mixed
                .get_or_init(|| {
                    let mixed: Arc<dyn LlmBackend> = Arc::new(super::mixed::MixedBackend::new(
                        Arc::clone(&self.forward),
                        Arc::clone(&entry.policy),
                    ));
                    mixed
                })
                .clone()),
            _ => Err(Error::NotFound(format!("mode {mode}"))),
        }
    }
}

//! 回放侧拥有剧本缓存，变更通知只刷新时间，真正访问时才加载。
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use crate::common::helpers::time::{Clock, SystemClock};
use crate::script_store::ScriptStore;

/// 剧本缓存容量不限制仓库中的剧本数量，淘汰后可从磁盘重载。
const CACHE_CAP: usize = 4096;
pub(crate) type Revision = (u64, u64);
type Cache = HashMap<String, (Revision, Arc<Script>)>;

pub struct ScriptLoader {
    store: Arc<dyn ScriptStore>,
    cache: RwLock<Cache>,
    last_update: AtomicU64,
}

impl ScriptLoader {
    pub fn new(store: Arc<dyn ScriptStore>) -> Self {
        Self {
            store,
            cache: RwLock::new(HashMap::new()),
            last_update: AtomicU64::new(0),
        }
    }

    pub fn load_latest(&self, id: &str) -> Result<Arc<Script>> {
        let revision = self.revision();
        if let Some((cached, script)) = self.cache.read().ok().and_then(|c| c.get(id).cloned()) {
            if cached == revision {
                return Ok(script);
            }
        }
        // 只有加载者串行。标脏不等待此锁，也不做磁盘 I/O。
        let mut cache = self
            .cache
            .write()
            .map_err(|_| Error::Internal("script cache lock poisoned".into()))?;
        let revision = self.revision();
        if let Some((cached, script)) = cache.get(id) {
            if *cached == revision {
                return Ok(Arc::clone(script));
            }
        }
        let script = Arc::new(self.store.get_script(id, None)?);
        // 保存加载开始时的时间。中途发生变更时，下一次访问仍会发现过期。
        cache.insert(id.to_string(), (revision, Arc::clone(&script)));
        if cache.len() > CACHE_CAP {
            if let Some(key) = cache.keys().next().cloned() {
                cache.remove(&key);
            }
        }
        Ok(script)
    }

    pub fn list_ids(&self) -> Result<Vec<String>> {
        Ok(self.store.list_meta()?.into_iter().map(|m| m.id).collect())
    }

    pub(crate) fn revision(&self) -> Revision {
        (
            self.store.revision(),
            self.last_update.load(Ordering::Acquire),
        )
    }

    pub(crate) fn mark_dirty(&self) {
        let now = SystemClock.now_us();
        // 同一微秒内的多个通知也推进时间，系统时钟回拨不会使标脏失效。
        let _ = self
            .last_update
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |previous| {
                Some(now.max(previous + 1))
            });
    }
}

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::common::helpers::error::{Error, Result};

use super::data::ControlState;

fn lock_err() -> Error {
    Error::Internal("control state lock poisoned".into())
}

/// 状态文件读写：加载（损坏容错）与原子保存（tmp + rename）。
pub struct StateStore {
    path: PathBuf,
}

impl StateStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// 加载状态：文件不存在返回默认；JSON 损坏则备份为 `*.corrupt.<ts>`、
    /// 记录告警并返回默认（启动不失败，行为回落 config 种子）。
    pub fn load(&self) -> Result<ControlState> {
        if !self.path.exists() {
            return Ok(ControlState::default());
        }
        let raw = fs::read_to_string(&self.path)?;
        match serde_json::from_str::<ControlState>(&raw) {
            Ok(state) => Ok(state),
            Err(e) => {
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let backup = PathBuf::from(format!("{}.corrupt.{ts}", self.path.display()));
                tracing::warn!(
                    path = %self.path.display(),
                    backup = %backup.display(),
                    error = %e,
                    "control state corrupted; backed up and starting from defaults"
                );
                let _ = fs::rename(&self.path, &backup);
                Ok(ControlState::default())
            }
        }
    }

    /// 原子保存：写 `*.tmp` 后 rename，避免半写文件。
    pub fn save(&self, state: &ControlState) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(state)?;
        let tmp = PathBuf::from(format!("{}.tmp", self.path.display()));
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// 内存态 + 落盘收口：所有控制面写路径经 `update` 统一保存。
pub struct ControlStateHandle {
    inner: RwLock<ControlState>,
    store: StateStore,
}

impl ControlStateHandle {
    pub fn new(store: StateStore, state: ControlState) -> Self {
        Self {
            inner: RwLock::new(state),
            store,
        }
    }

    pub fn snapshot(&self) -> Result<ControlState> {
        self.inner.read().map(|s| s.clone()).map_err(|_| lock_err())
    }

    /// 更新内存状态并原子落盘；保存失败返回错误（内存已更新，下次变更重试）。
    pub fn update(&self, f: impl FnOnce(&mut ControlState)) -> Result<()> {
        let mut guard = self.inner.write().map_err(|_| lock_err())?;
        f(&mut guard);
        let snapshot = guard.clone();
        drop(guard);
        self.store.save(&snapshot)
    }
}

/// 便捷构造：Arc 包装的 handle。
pub fn create_state_handle(store: StateStore, state: ControlState) -> Arc<ControlStateHandle> {
    Arc::new(ControlStateHandle::new(store, state))
}

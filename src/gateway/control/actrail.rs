//! AcTrail 同步抓取偏好：录制/回放是否用 actrailctl 包装 agent 进程。
//!
//! run.sh 在每次 record/replay 前经 `GET /internal/actrail-preference`
//! 查询全局开关（task.json `actrail` 字段可 per-task 覆盖）。持久化到
//! 运行目录 `data/actrail-preference.json`（原子写），默认关闭。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::common::helpers::error::{Error, Result};

/// 偏好载荷（`GET/PUT /internal/actrail-preference` 的 JSON 形态）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActrailPreference {
    pub enabled: bool,
}

impl Default for ActrailPreference {
    fn default() -> Self {
        Self { enabled: false }
    }
}

/// 内存态 + 落盘收口：有路径时原子保存（tmp + rename，同 StateStore 约定）；
/// 无路径的默认实例仅内存生效（测试 Gateway 用，PUT 不报错但不持久）。
pub struct ActrailPreferenceHandle {
    inner: RwLock<ActrailPreference>,
    path: Option<PathBuf>,
}

impl ActrailPreferenceHandle {
    /// 纯内存默认实例（enabled=false，不落盘）。
    pub fn in_memory() -> Arc<Self> {
        Arc::new(Self {
            inner: RwLock::new(ActrailPreference::default()),
            path: None,
        })
    }

    /// 启动加载：文件不存在或损坏时回落默认（disabled），不阻断启动。
    pub fn load(path: PathBuf) -> Arc<Self> {
        let preference = match Self::read_from(&path) {
            Ok(preference) => preference,
            Err(error) => {
                if path.exists() {
                    tracing::warn!(
                        path = %path.display(),
                        error = %error,
                        "actrail preference unreadable; defaulting to disabled"
                    );
                }
                ActrailPreference::default()
            }
        };
        Arc::new(Self {
            inner: RwLock::new(preference),
            path: Some(path),
        })
    }

    fn read_from(path: &Path) -> Result<ActrailPreference> {
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn get(&self) -> Result<ActrailPreference> {
        self.inner
            .read()
            .map(|guard| guard.clone())
            .map_err(|_| Error::Internal("actrail preference lock poisoned".into()))
    }

    pub fn set(&self, preference: ActrailPreference) -> Result<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| Error::Internal("actrail preference lock poisoned".into()))?;
        if let Some(path) = &self.path {
            let json = serde_json::to_string_pretty(&preference)?;
            let tmp = PathBuf::from(format!("{}.tmp", path.display()));
            fs::write(&tmp, json)?;
            fs::rename(&tmp, path)?;
        }
        *guard = preference;
        Ok(())
    }
}

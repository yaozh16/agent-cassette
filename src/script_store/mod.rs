//! 剧本仓库（版本化文件存储 / 元数据）。

use std::sync::Arc;

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::Result;

pub mod config;
pub mod file_store;
pub mod grouped;
pub mod meta;

pub use config::*;
pub use file_store::*;
pub use grouped::*;
pub use meta::*;

pub trait ScriptStore: Send + Sync {
    fn put_script(&self, script: &Script) -> Result<()>;
    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script>;
    fn latest_version(&self, id: &str) -> Result<u32>;
    fn list_meta(&self) -> Result<Vec<ScriptMeta>>;
    fn delete_script(&self, id: &str) -> Result<()>;
}

/// 剧本就地更新通知：录制追加/更新节点后，直接把新剧本推给回放侧，
/// 回放引擎就地插入内存索引，无需指纹重建。
pub trait ScriptUpdateSink: Send + Sync {
    fn on_script_updated(&self, script: Arc<Script>);
}

/// 按配置创建剧本仓库（默认文件系统实现）。
pub fn create_store(cfg: &ScriptStoreConfig) -> Result<Arc<dyn ScriptStore>> {
    FileScriptStore::open(cfg)
}

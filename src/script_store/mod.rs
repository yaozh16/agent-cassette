//! 剧本仓库（版本化文件存储 / 元数据）。

use std::sync::Arc;

use crate::common::contracts::script::{Script, ScriptMeta};
use crate::common::helpers::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub mod config;
mod edit;
mod factory;
pub mod file_store;
pub mod grouped;
mod health;
pub mod meta;

pub use config::*;
pub use edit::ScriptSnapshot;
pub use factory::*;
pub use file_store::*;
pub use grouped::*;
pub use meta::*;

pub trait ScriptStore: Send + Sync {
    fn put_script(&self, script: &Script) -> Result<()>;
    /// 录制实时写入：不递增回放索引 revision（回放侧由 ScriptUpdateSink 就地插入索引）。
    fn put_script_live(&self, script: &Script) -> Result<()> {
        self.put_script(script)
    }
    /// 在单个 per-id 事务内读取当前剧本、合并录制节点并持久化。
    fn merge_script_live(&self, incoming: &Script) -> Result<Script>;
    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script>;
    fn latest_version(&self, id: &str) -> Result<u32>;
    fn list_meta(&self) -> Result<Vec<ScriptMeta>>;
    fn delete_script(&self, id: &str) -> Result<()>;
    /// 写入代际号：任何 put/delete 递增，供回放指纹 O(1) 比较。
    fn revision(&self) -> u64 {
        0
    }
    /// 主动递增代际号（如候选集变更等索引相关元数据变化）。
    fn bump_revision(&self) {}

    /// 严格读取：逐行解析失败 / node_count 不一致 / 节点为空均报错（编辑与健康检查用）。
    fn get_script_strict(&self, id: &str, version: Option<u32>) -> Result<Script> {
        self.get_script(id, version)
    }

    /// 返回可用于条件编辑的最新剧本及其持久 revision。
    fn get_script_snapshot(&self, id: &str) -> Result<ScriptSnapshot>;

    /// revision 匹配时原子替换最新剧本；不匹配表示期间已有录制或其他编辑。
    fn replace_script(
        &self,
        id: &str,
        expected_revision: u64,
        script: &Script,
    ) -> Result<ScriptSnapshot>;

    /// 单个剧本最新磁盘版本的健康状态。
    fn script_health(&self, id: &str) -> Result<ScriptHealth>;

    /// 目录级健康扫描：暴露缺失 / 损毁 / 正常状态（含列表不可见的坏剧本）。
    fn health_scan(&self) -> Result<Vec<ScriptHealth>> {
        Ok(self
            .list_meta()?
            .into_iter()
            .map(|m| ScriptHealth {
                id: m.id,
                status: ScriptHealthStatus::Ok,
                version: Some(m.version),
                error: None,
            })
            .collect())
    }

    /// 负载画像 sidecar：剧本目录内的独立 JSON 文件（不参与版本/索引/修订），
    /// 随目录删除级联清理。默认实现不支持写入。
    fn put_sidecar(&self, id: &str, name: &str, value: &serde_json::Value) -> Result<()> {
        let _ = (id, name, value);
        Err(Error::Internal(
            "sidecar not supported by this store".into(),
        ))
    }

    /// 读取 sidecar；文件不存在返回 `None`。默认实现视为不存在（降级）。
    fn get_sidecar(&self, id: &str, name: &str) -> Result<Option<serde_json::Value>> {
        let _ = (id, name);
        Ok(None)
    }
}

/// 剧本健康状态：normal / 缺失（meta 不存在）/ 损毁（meta 不可解析、节点行坏、node_count 不一致、节点为空）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptHealthStatus {
    Ok,
    Missing,
    Corrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptHealth {
    pub id: String,
    pub status: ScriptHealthStatus,
    pub version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 剧本就地更新通知：录制追加/更新节点后，把写入前后的剧本推给回放侧，
/// 回放引擎据此计算真实增量并就地更新内存索引，无需指纹重建。
pub trait ScriptUpdateSink: Send + Sync {
    fn on_script_updated(&self, previous: Option<Arc<Script>>, script: Arc<Script>);
}

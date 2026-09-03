//! 剧本条件编辑契约：以持久 revision 防止编辑覆盖并发录制结果。

use serde::{Deserialize, Serialize};

use crate::common::contracts::script::{MatchKey, Script, ScriptMeta, ScriptNode};
use crate::common::helpers::error::{Error, Result};

use super::{ScriptHealth, ScriptHealthStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptSnapshot {
    pub script: Script,
    pub revision: u64,
}

pub(crate) fn match_key_repr(key: &MatchKey) -> String {
    match key {
        MatchKey::Exact(value) => format!("e:{value}"),
        MatchKey::Prefix(value) => format!("p:{value}"),
        MatchKey::Structured(value) => format!("s:{value:?}"),
    }
}

pub(crate) fn lock_err<E>(_error: E) -> Error {
    Error::Internal("script store lock poisoned".into())
}

pub(crate) fn merge_recording(mut current: Script, incoming: &Script) -> Script {
    for node in &incoming.nodes {
        if let Some(existing) = current
            .nodes
            .iter_mut()
            .find(|existing| existing.match_key == node.match_key)
        {
            *existing = node.clone();
        } else {
            current.nodes.push(node.clone());
        }
    }
    if current.request_raw.is_none() {
        current.request_raw = incoming.request_raw.clone();
    }
    current
}

pub(crate) fn validate_strict_nodes(
    id: &str,
    version: u32,
    meta: &ScriptMeta,
    nodes: &[ScriptNode],
) -> Result<()> {
    if nodes.is_empty() {
        return Err(Error::Invalid(format!(
            "script {id} v{version} has no nodes"
        )));
    }
    if meta.node_count != nodes.len() {
        return Err(Error::Invalid(format!(
            "script {id} v{version} node_count {} != actual {}",
            meta.node_count,
            nodes.len()
        )));
    }
    Ok(())
}

impl ScriptHealth {
    pub(crate) fn ok(id: &str, version: u32) -> Self {
        Self {
            id: id.to_string(),
            status: ScriptHealthStatus::Ok,
            version: Some(version),
            error: None,
        }
    }

    pub(crate) fn missing(id: &str, error: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            status: ScriptHealthStatus::Missing,
            version: None,
            error: Some(error.into()),
        }
    }

    pub(crate) fn corrupted(id: &str, version: Option<u32>, error: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            status: ScriptHealthStatus::Corrupted,
            version,
            error: Some(error.into()),
        }
    }
}

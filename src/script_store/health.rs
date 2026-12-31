//! 文件剧本仓库的最新版本健康检查。

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::common::contracts::script::{ScriptMeta, ScriptNode};
use crate::common::helpers::error::{Error, Result};

use super::ScriptHealth;

#[derive(Deserialize)]
struct MetaEnvelope {
    meta: ScriptMeta,
}

pub(super) fn script_health(root: &Path, id: &str) -> Result<ScriptHealth> {
    let dir = root.join(id);
    if !dir.is_dir() {
        return Ok(ScriptHealth::missing(id, "meta file missing"));
    }
    let Some((version, path)) = latest_meta(&dir)? else {
        return Ok(ScriptHealth::missing(id, "meta file missing"));
    };
    let envelope = match fs::read(&path)
        .map_err(Error::from)
        .and_then(|data| serde_json::from_slice::<MetaEnvelope>(&data).map_err(Error::from))
    {
        Ok(envelope) => envelope,
        Err(error) => {
            return Ok(ScriptHealth::corrupted(
                id,
                Some(version),
                error.to_string(),
            ))
        }
    };
    if envelope.meta.id != id || envelope.meta.version != version {
        return Ok(ScriptHealth::corrupted(
            id,
            Some(version),
            format!(
                "meta identity mismatch: body {} v{}, path {id} v{version}",
                envelope.meta.id, envelope.meta.version
            ),
        ));
    }
    match read_nodes_strict(&dir, id, version)
        .and_then(|nodes| validate_nodes(id, version, &envelope.meta, &nodes))
    {
        Ok(()) => Ok(ScriptHealth::ok(id, version)),
        Err(error) => Ok(ScriptHealth::corrupted(
            id,
            Some(version),
            error.to_string(),
        )),
    }
}

fn latest_meta(dir: &Path) -> Result<Option<(u32, PathBuf)>> {
    let mut latest = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(version) = name.to_str().and_then(meta_file_version) else {
            continue;
        };
        if latest
            .as_ref()
            .map(|(current, _)| version > *current)
            .unwrap_or(true)
        {
            latest = Some((version, entry.path()));
        }
    }
    Ok(latest)
}

fn meta_file_version(name: &str) -> Option<u32> {
    name.strip_prefix('v')
        .and_then(|name| name.strip_suffix(".meta.json"))
        .and_then(|version| version.parse().ok())
}

fn read_nodes_strict(dir: &Path, id: &str, version: u32) -> Result<Vec<ScriptNode>> {
    let raw = fs::read_to_string(dir.join(format!("v{version}.nodes.jsonl")))?;
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .enumerate()
        .map(|(line, value)| {
            serde_json::from_str(value).map_err(|error| {
                Error::Invalid(format!(
                    "script {id} v{version} node line {} malformed: {error}",
                    line + 1
                ))
            })
        })
        .collect()
}

fn validate_nodes(id: &str, version: u32, meta: &ScriptMeta, nodes: &[ScriptNode]) -> Result<()> {
    if nodes.is_empty() || meta.node_count != nodes.len() {
        return Err(Error::Invalid(format!(
            "script {id} v{version} node_count {} != actual {}",
            meta.node_count,
            nodes.len()
        )));
    }
    Ok(())
}

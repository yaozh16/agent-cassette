//! 剧本编辑一致性校验：保证写入的剧本仍可被严格加载与回放索引消费。

use crate::common::contracts::script::{MatchKey, Script};
use crate::common::helpers::error::{Error, Result};

pub fn validate_script(script: &Script, path_id: &str, current_version: u32) -> Result<()> {
    crate::common::helpers::validate_id(&script.meta.id)?;
    if script.meta.id != path_id {
        return Err(Error::Invalid(format!(
            "body meta.id {} != path id {path_id}",
            script.meta.id
        )));
    }
    if script.meta.version != current_version {
        return Err(Error::Invalid(format!(
            "version {} != current {current_version} (edit in place, version immutable)",
            script.meta.version
        )));
    }
    if script.nodes.is_empty() {
        return Err(Error::Invalid("script must have at least one node".into()));
    }
    if script.meta.node_count != script.nodes.len() {
        return Err(Error::Invalid(format!(
            "meta.node_count {} != nodes.len() {}",
            script.meta.node_count,
            script.nodes.len()
        )));
    }
    for (i, node) in script.nodes.iter().enumerate() {
        match &node.match_key {
            MatchKey::Exact(s) if s.is_empty() => {
                return Err(Error::Invalid(format!("node {i} exact match_key is empty")));
            }
            MatchKey::Prefix(p) if p.is_empty() => {
                return Err(Error::Invalid(format!(
                    "node {i} prefix match_key is empty"
                )));
            }
            MatchKey::Structured(k)
                if k.model.is_none() && k.first_role.is_none() && k.prefix.is_none() =>
            {
                return Err(Error::Invalid(format!(
                    "node {i} structured match_key has no fields"
                )));
            }
            _ => {}
        }
        if !node.weight.is_finite() || node.weight <= 0.0 {
            return Err(Error::Invalid(format!(
                "node {i} weight must be finite and > 0"
            )));
        }
    }
    Ok(())
}

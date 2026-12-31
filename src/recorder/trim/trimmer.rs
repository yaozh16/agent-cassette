use std::sync::Arc;

use crate::common::contracts::script::Script;
use crate::common::helpers::error::Result;

use crate::recorder::trim::config::TrimConfig;

pub trait ToolTrim: Send + Sync {
    fn trim(&self, script: Script) -> Result<Script>;
}

/// 按允许列表剪切工具调用；列表为空表示全部保留。
pub struct AllowListTrim {
    allow: Vec<String>,
}

impl AllowListTrim {
    pub fn new(cfg: &TrimConfig) -> Self {
        Self {
            allow: cfg.allow_tools.clone(),
        }
    }
}

impl ToolTrim for AllowListTrim {
    fn trim(&self, mut script: Script) -> Result<Script> {
        if self.allow.is_empty() {
            return Ok(script);
        }
        for node in &mut script.nodes {
            // 工具调用按 index 跨 chunk 分段：首片段带 name，续片段 name 为空。
            // 按 name 过滤时续片段会整条被丢，导致 allowed 工具的 arguments 丢失；
            // 这里记录每个 index 的归属，续片段跟随同 index 首片段的判定。
            let mut allowed: std::collections::HashMap<usize, bool> =
                std::collections::HashMap::new();
            for chunk in &mut node.response.chunks {
                let mut kept = Vec::with_capacity(chunk.tool_calls.len());
                for (i, tc) in chunk.tool_calls.iter().enumerate() {
                    if tc.function.name.is_empty() {
                        // 续片段：仅当同 index 首片段属于允许列表时保留
                        if allowed.get(&i) == Some(&true) {
                            kept.push(tc.clone());
                        }
                    } else if self.allow.iter().any(|a| a == &tc.function.name) {
                        allowed.insert(i, true);
                        kept.push(tc.clone());
                    } else {
                        allowed.insert(i, false);
                    }
                }
                chunk.tool_calls = kept;
            }
        }
        Ok(script)
    }
}

pub fn create_trim(cfg: &TrimConfig) -> Arc<dyn ToolTrim> {
    Arc::new(AllowListTrim::new(cfg))
}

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
            for chunk in &mut node.response.chunks {
                chunk
                    .tool_calls
                    .retain(|tc| self.allow.iter().any(|a| a == &tc.function.name));
            }
        }
        Ok(script)
    }
}

pub fn create_trim(cfg: &TrimConfig) -> Arc<dyn ToolTrim> {
    Arc::new(AllowListTrim::new(cfg))
}

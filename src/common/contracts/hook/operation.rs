use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HookOperationKind {
    CliExecute,
}

impl HookOperationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CliExecute => "cli_execute",
        }
    }
}

impl fmt::Display for HookOperationKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookOperation {
    pub kind: HookOperationKind,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub payload: serde_json::Value,
}

impl HookOperation {
    pub fn validate(&self) -> Result<(), String> {
        if self.version == 0 {
            return Err("hook operation version must be greater than zero".to_string());
        }
        Ok(())
    }
}

const fn default_version() -> u32 {
    1
}

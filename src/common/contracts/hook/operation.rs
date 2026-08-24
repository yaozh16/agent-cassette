use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookOperation {
    pub kind: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub payload: serde_json::Value,
}

impl HookOperation {
    pub fn validate(&self) -> Result<(), String> {
        if self.kind.trim().is_empty() {
            return Err("hook operation kind must not be empty".to_string());
        }
        if self.version == 0 {
            return Err("hook operation version must be greater than zero".to_string());
        }
        Ok(())
    }
}

const fn default_version() -> u32 {
    1
}

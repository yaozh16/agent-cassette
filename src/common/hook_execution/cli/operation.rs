use serde::Deserialize;

use crate::common::contracts::hook::HookOperation;
use crate::common::helpers::error::{Error, Result};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CliExecuteOperation {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl CliExecuteOperation {
    pub fn from_operation(operation: &HookOperation) -> Result<Self> {
        if operation.version != 1 {
            return Err(Error::Unsupported(format!(
                "cli_execute hook version {}",
                operation.version
            )));
        }
        let parsed: Self = serde_json::from_value(operation.payload.clone())?;
        if parsed.program.trim().is_empty() {
            return Err(Error::Invalid(
                "cli_execute program must not be empty".to_string(),
            ));
        }
        Ok(parsed)
    }
}

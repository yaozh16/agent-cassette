//! Configuration fields and generated documentation for common::hook_execution.

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::helpers::error::{Error, Result};

use super::cli::CliExecuteConfig;

#[derive(Debug, Clone, Default, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HookExecutionConfig {
    /// CLI hook process execution settings.
    #[serde(default)]
    pub cli: CliExecuteConfig,
}

impl HookExecutionConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.cli.timeout_ms == 0 {
            return Err(Error::Invalid(
                "hook execution cli.timeout_ms must be greater than zero".to_string(),
            ));
        }
        if self
            .cli
            .allowed_programs
            .iter()
            .any(|program| program.trim().is_empty())
        {
            return Err(Error::Invalid(
                "hook execution cli.allowed_programs must not contain empty values".to_string(),
            ));
        }
        Ok(())
    }
}

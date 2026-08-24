use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;

use crate::common::contracts::hook::HookOperation;
use crate::common::helpers::error::{Error, Result};
use crate::common::hook_execution::HookExecutor;

use super::config::CliExecuteConfig;
use super::operation::CliExecuteOperation;

pub(in crate::common::hook_execution) struct CliExecuteExecutor {
    config: CliExecuteConfig,
    current_dir: Option<std::path::PathBuf>,
}

impl CliExecuteExecutor {
    pub fn new(config: CliExecuteConfig) -> Self {
        Self {
            config,
            current_dir: None,
        }
    }

    pub fn new_in(config: CliExecuteConfig, current_dir: std::path::PathBuf) -> Self {
        Self {
            config,
            current_dir: Some(current_dir),
        }
    }
}

#[async_trait]
impl HookExecutor for CliExecuteExecutor {
    fn kind(&self) -> &'static str {
        "cli_execute"
    }

    fn validate(&self, operation: &HookOperation) -> Result<()> {
        if !self.config.enabled {
            return Err(Error::Unsupported(
                "cli_execute hook execution is disabled".to_string(),
            ));
        }
        if self.config.timeout_ms == 0 {
            return Err(Error::Invalid(
                "cli_execute timeout_ms must be greater than zero".to_string(),
            ));
        }
        let command = CliExecuteOperation::from_operation(operation)?;
        if !self.config.allowed_programs.is_empty()
            && !self
                .config
                .allowed_programs
                .iter()
                .any(|allowed| allowed == &command.program)
        {
            return Err(Error::Invalid(format!(
                "cli_execute program '{}' is not allowed",
                command.program
            )));
        }
        Ok(())
    }

    async fn execute(&self, operation: &HookOperation) -> Result<()> {
        self.validate(operation)?;
        let command = CliExecuteOperation::from_operation(operation)?;
        let mut child = Command::new(&command.program);
        if let Some(current_dir) = &self.current_dir {
            child.current_dir(current_dir);
        }
        child
            .args(&command.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let status = tokio::time::timeout(
            Duration::from_millis(self.config.timeout_ms),
            child.status(),
        )
        .await
        .map_err(|_| {
            Error::Provider(format!(
                "cli_execute timed out after {} ms",
                self.config.timeout_ms
            ))
        })??;
        if !status.success() {
            return Err(Error::Provider(format!(
                "cli_execute exited with status {status}"
            )));
        }
        Ok(())
    }
}

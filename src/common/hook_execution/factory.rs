use std::sync::Arc;

use async_trait::async_trait;

use crate::common::contracts::hook::{HookOperation, HookOperationKind};
use crate::common::helpers::error::{Error, Result};

use super::cli::CliExecuteExecutor;
use super::{HookExecution, HookExecutionConfig, HookExecutor};

struct DefaultHookExecution {
    cli_execute: Arc<dyn HookExecutor>,
}

impl DefaultHookExecution {
    fn executor(&self, kind: HookOperationKind) -> &dyn HookExecutor {
        match kind {
            HookOperationKind::CliExecute => self.cli_execute.as_ref(),
        }
    }
}

#[async_trait]
impl HookExecution for DefaultHookExecution {
    fn validate(&self, operation: &HookOperation) -> Result<()> {
        operation.validate().map_err(Error::Invalid)?;
        self.executor(operation.kind).validate(operation)
    }

    async fn execute(&self, operation: &HookOperation) -> Result<()> {
        self.validate(operation)?;
        self.executor(operation.kind).execute(operation).await
    }
}

pub fn create_hook_execution(config: &HookExecutionConfig) -> Arc<dyn HookExecution> {
    create(config, None)
}

pub fn create_hook_execution_in(
    config: &HookExecutionConfig,
    directory: &crate::common::operation_directory::OperationDirectory,
) -> Arc<dyn HookExecution> {
    create(config, Some(directory.root().to_path_buf()))
}

fn create(
    config: &HookExecutionConfig,
    current_dir: Option<std::path::PathBuf>,
) -> Arc<dyn HookExecution> {
    let cli_execute: Arc<dyn HookExecutor> = match current_dir {
        Some(current_dir) => Arc::new(CliExecuteExecutor::new_in(config.cli.clone(), current_dir)),
        None => Arc::new(CliExecuteExecutor::new(config.cli.clone())),
    };
    Arc::new(DefaultHookExecution { cli_execute })
}

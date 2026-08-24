use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::common::contracts::hook::HookOperation;
use crate::common::helpers::error::{Error, Result};

use super::cli::CliExecuteExecutor;
use super::{HookExecution, HookExecutionConfig, HookExecutor};

struct DefaultHookExecution {
    executors: HashMap<&'static str, Arc<dyn HookExecutor>>,
}

#[async_trait]
impl HookExecution for DefaultHookExecution {
    fn validate(&self, operation: &HookOperation) -> Result<()> {
        operation.validate().map_err(Error::Invalid)?;
        let executor = self.executors.get(operation.kind.as_str()).ok_or_else(|| {
            Error::Unsupported(format!("hook operation kind '{}'", operation.kind))
        })?;
        executor.validate(operation)
    }

    async fn execute(&self, operation: &HookOperation) -> Result<()> {
        self.validate(operation)?;
        let executor = self.executors.get(operation.kind.as_str()).ok_or_else(|| {
            Error::Unsupported(format!("hook operation kind '{}'", operation.kind))
        })?;
        executor.execute(operation).await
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
    let cli: Arc<dyn HookExecutor> = match current_dir {
        Some(current_dir) => Arc::new(CliExecuteExecutor::new_in(config.cli.clone(), current_dir)),
        None => Arc::new(CliExecuteExecutor::new(config.cli.clone())),
    };
    let mut executors: HashMap<&'static str, Arc<dyn HookExecutor>> = HashMap::new();
    executors.insert(cli.kind(), cli);
    Arc::new(DefaultHookExecution { executors })
}

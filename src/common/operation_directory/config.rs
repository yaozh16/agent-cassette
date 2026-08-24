use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperationDirectoryConfig {
    #[serde(default = "default_root")]
    pub root: PathBuf,
}

impl crate::common::config::Config for OperationDirectoryConfig {
    fn summary() -> &'static str {
        "instance-scoped base directory for relative runtime paths"
    }

    fn example() -> &'static str {
        "root = \".\""
    }

    fn validate(&self) -> crate::common::helpers::error::Result<()> {
        if self.root.as_os_str().is_empty() {
            return Err(crate::common::helpers::error::Error::configuration(
                "root",
                "an absolute or relative directory path",
                "\".\" or \"/var/lib/agent-cassette\"",
                "\"\"",
            ));
        }
        Ok(())
    }
}

impl Default for OperationDirectoryConfig {
    fn default() -> Self {
        Self {
            root: default_root(),
        }
    }
}

fn default_root() -> PathBuf {
    PathBuf::from(".")
}

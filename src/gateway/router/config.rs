use serde::{Deserialize, Serialize};

use crate::control::runtime::policy::Mode;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterConfig {
    #[serde(default)]
    pub default_mode: Mode,
}

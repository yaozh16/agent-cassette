use serde::{Deserialize, Serialize};

use crate::control::runtime::policy::Mode;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterConfig {
    #[serde(default)]
    pub default_mode: Mode,
    /// 可访问的模式路径集合（/mode/<mode>/...），未列出的模式返回 404。
    #[serde(default = "default_enabled_modes")]
    pub enabled_modes: Vec<String>,
}

fn default_enabled_modes() -> Vec<String> {
    vec![
        "forward".to_string(),
        "record".to_string(),
        "replay".to_string(),
        "replay-proxy".to_string(),
        "mixed".to_string(),
    ]
}

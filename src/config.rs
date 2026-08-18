//! 根配置：AppConfig（强类型装配）与 section 注册表。

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::config::{Config, SectionSpec};
use crate::common::helpers::error::Result;
use crate::control::config::ControlConfig;
use crate::control::group::ServiceGroupConfig;
use crate::gateway::GatewayConfig;
use crate::proxy::ProxyConfig;
use crate::recorder::RecorderConfig;
use crate::replay::ReplayConfig;
use crate::script_store::ScriptStoreConfig;
use crate::telemetry::TelemetryConfig;

/// 顶层强类型装配：字段名即 TOML section 名，仅此一处感知 section。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    pub gateway: GatewayConfig,
    pub proxy: ProxyConfig,
    pub recorder: RecorderConfig,
    pub replay: ReplayConfig,
    pub script_store: ScriptStoreConfig,
    pub control: ControlConfig,
    pub telemetry: TelemetryConfig,
    #[serde(default)]
    pub service_groups: HashMap<String, ServiceGroupConfig>,
}

impl Config for AppConfig {
    fn validate(&self) -> Result<()> {
        self.gateway.validate()?;
        self.proxy.validate()?;
        self.recorder.validate()?;
        self.replay.validate()?;
        self.script_store.validate()?;
        self.control.validate()?;
        self.telemetry.validate()?;
        for (id, group) in &self.service_groups {
            crate::common::helpers::validate_id(id)?;
            if id == "default" {
                return Err(crate::common::helpers::error::Error::Invalid(
                    "service group id 'default' is reserved".into(),
                ));
            }
            group.validate()?;
        }
        Ok(())
    }
}

impl AppConfig {
    /// 根配置的文件级入口：整段 TOML 解析 + 逐层校验（仅根配置持有）。
    pub fn from_toml_str(s: &str) -> Result<Self> {
        let cfg: Self = toml::from_str(s).map_err(|e| {
            crate::common::helpers::error::Error::Invalid(format!("config toml: {e}"))
        })?;
        cfg.validate()?;
        Ok(cfg)
    }
}

/// section 注册表：运行时装配与生成/UI 消费共用的唯一映射。
pub fn config_sections() -> Vec<SectionSpec> {
    vec![
        SectionSpec::new("gateway", GatewayConfig::schema),
        SectionSpec::new("proxy", ProxyConfig::schema),
        SectionSpec::new("recorder", RecorderConfig::schema),
        SectionSpec::new("replay", ReplayConfig::schema),
        SectionSpec::new("script_store", ScriptStoreConfig::schema),
        SectionSpec::new("control", ControlConfig::schema),
        SectionSpec::new("telemetry", TelemetryConfig::schema),
    ]
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            gateway: Default::default(),
            proxy: Default::default(),
            recorder: Default::default(),
            replay: Default::default(),
            script_store: Default::default(),
            control: Default::default(),
            telemetry: Default::default(),
            service_groups: std::collections::HashMap::new(),
        }
    }
}

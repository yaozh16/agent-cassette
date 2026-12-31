//! 根配置：AppConfig（强类型装配）与 section 注册表。

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::common::config::{Config, SectionSpec};
use crate::common::helpers::error::Result;
use crate::common::operation_directory::OperationDirectoryConfig;
use crate::control::config::ControlConfig;
use crate::control::group::ServiceGroupConfig;
use crate::gateway::GatewayConfig;
use crate::mcp::McpConfig;
use crate::proxy::ProxyConfig;
use crate::recorder::RecorderConfig;
use crate::replay::ReplayConfig;
use crate::script_store::ScriptStoreConfig;
use crate::telemetry::TelemetryConfig;

/// 顶层强类型装配：字段名即 TOML section 名，仅此一处感知 section。
#[derive(Debug, Clone, Serialize, toml_config_fill::Config, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    /// Base directory for runtime files.
    #[serde(default)]
    pub operation_directory: OperationDirectoryConfig,
    /// HTTP gateway and routing settings.
    pub gateway: GatewayConfig,
    /// Upstream forwarding and governance settings.
    pub proxy: ProxyConfig,
    /// Script recording and export settings.
    pub recorder: RecorderConfig,
    /// Script replay, timing, and fault settings.
    pub replay: ReplayConfig,
    /// Shared script storage settings.
    pub script_store: ScriptStoreConfig,
    /// Runtime control and persistent state settings.
    pub control: ControlConfig,
    /// Telemetry buffering and export settings.
    pub telemetry: TelemetryConfig,
    /// MCP stdio recording and replay settings.
    #[serde(default)]
    pub mcp: McpConfig,
    /// E2B tool session and trace settings.
    #[serde(default)]
    pub tool: crate::tool::ToolConfig,
    /// HTTP traffic recording and replay settings.
    #[serde(default)]
    pub vcr: crate::vcr::VcrConfig,
    /// Named service groups keyed by group ID. An empty table defines no additional groups. The ID default is reserved.
    #[serde(default)]
    pub service_groups: HashMap<String, ServiceGroupConfig>,
}

impl Config for AppConfig {
    fn validate(&self) -> Result<()> {
        self.operation_directory
            .validate()
            .map_err(|error| error.within_configuration("operation_directory"))?;
        self.gateway.validate()?;
        self.proxy.validate()?;
        self.recorder.validate()?;
        self.replay.validate()?;
        self.script_store.validate()?;
        self.control.validate()?;
        self.telemetry.validate()?;
        self.mcp.validate()?;
        self.vcr.validate()?;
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
        let document = s
            .parse::<toml_config_fill::toml_edit::DocumentMut>()
            .map_err(toml_config_fill::ConfigError::from)?;
        let (config, _) =
            <Self as toml_config_fill::Config>::parse_toml_table(document.as_table())?;
        config.validate()?;
        Ok(config)
    }
}

/// section 注册表：运行时装配与生成/UI 消费共用的唯一映射。
pub fn config_sections() -> Vec<SectionSpec> {
    vec![
        SectionSpec::new(
            "operation_directory",
            OperationDirectoryConfig::schema,
            OperationDirectoryConfig::summary(),
        ),
        SectionSpec::new("gateway", GatewayConfig::schema, GatewayConfig::summary()),
        SectionSpec::new("proxy", ProxyConfig::schema, ProxyConfig::summary()),
        SectionSpec::new(
            "recorder",
            RecorderConfig::schema,
            RecorderConfig::summary(),
        ),
        SectionSpec::new("replay", ReplayConfig::schema, ReplayConfig::summary()),
        SectionSpec::new(
            "script_store",
            ScriptStoreConfig::schema,
            ScriptStoreConfig::summary(),
        ),
        SectionSpec::new("control", ControlConfig::schema, ControlConfig::summary()),
        SectionSpec::new(
            "telemetry",
            TelemetryConfig::schema,
            TelemetryConfig::summary(),
        ),
        SectionSpec::new("tool", crate::tool::ToolConfig::schema, "E2B tool trace"),
        SectionSpec::new("mcp", McpConfig::schema, McpConfig::summary()),
        SectionSpec::new(
            "vcr",
            crate::vcr::VcrConfig::schema,
            crate::vcr::VcrConfig::summary(),
        ),
    ]
}

impl toml_config_fill::RootConfig for AppConfig {}

impl AppConfig {
    fn template() -> Self {
        let mut config = Self::default();
        config.proxy.provider = crate::proxy::provider::config::ProviderConfig::template();
        config
    }

    pub fn refresh_file(path: &std::path::Path, overwrite_comments: bool) -> Result<()> {
        use toml_config_fill::RootConfig;
        if !path.try_exists()? {
            Self::template().update(path, &[])?;
        } else if overwrite_comments {
            Self::load(path, &[])?.update(path, &[])?;
        } else {
            Self::load_and_save(path, &[])?;
        }
        Ok(())
    }
}

pub fn render_default_toml(annotate: bool) -> String {
    let config = AppConfig::template();
    if annotate {
        let table = toml_config_fill::Config::to_toml_table(&config);
        toml_config_fill::toml_edit::DocumentMut::from(table).to_string()
    } else {
        toml_config_fill::toml_edit::ser::to_string(&config).expect("configuration template")
    }
}

/// 生成配置文档（markdown 表格，字段/类型/默认/说明来自 schema）。
pub fn render_config_docs_md() -> String {
    let mut out = String::from(
        "# 配置参考\n\n<!--\n由 agent-cassette gen-config 从配置 schema 自动生成，请修改 schema 后重新生成。\n-->\n\n",
    );
    for spec in config_sections() {
        let schema: serde_json::Value = (spec.schema)().into();
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(&format!("## {}\n\n", spec.path));
        if !spec.summary.is_empty() {
            out.push_str(&format!("> {}\n\n", spec.summary));
        }
        out.push_str("| 字段 | 类型 | 默认 | 说明 |\n|---|---|---|---|\n");
        let mut rows = Vec::new();
        collect_doc_fields(&schema, &schema, spec.path, &mut rows);
        for (path, ty, default, desc) in rows {
            out.push_str(&format!("| `{path}` | `{ty}` | `{default}` | {desc} |\n"));
        }
    }
    out
}

fn collect_doc_fields(
    schema: &serde_json::Value,
    root: &serde_json::Value,
    prefix: &str,
    rows: &mut Vec<(String, String, String, String)>,
) {
    let wrapper_default = schema.get("default");
    let s = resolve_ref(schema, root);
    if let Some(props) = s.get("properties").and_then(|p| p.as_object()) {
        for (k, v) in props {
            let path = format!("{prefix}.{k}");
            let child = resolve_ref(v, root);
            if child.get("properties").is_some() {
                if let Some(default) = v.get("default") {
                    let description = v["description"].as_str().unwrap_or_default();
                    rows.push((
                        path.clone(),
                        "object".into(),
                        default.to_string(),
                        description.into(),
                    ));
                }
                collect_doc_fields(child, root, &path, rows);
            } else {
                if let Some(any) = child.get("anyOf").and_then(|a| a.as_array()) {
                    for alt in any {
                        if alt.get("type").and_then(|t| t.as_str()) != Some("null") {
                            collect_doc_fields(alt, root, &path, rows);
                            break;
                        }
                    }
                    continue;
                }
                let ty = child
                    .get("type")
                    .and_then(|t| t.as_str())
                    .unwrap_or("object")
                    .to_string();
                let default = child
                    .get("default")
                    .or_else(|| v.get("default"))
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| "-".into());
                let default = if default == "null" {
                    "-".into()
                } else {
                    default
                };
                let desc = v
                    .get("description")
                    .or_else(|| child.get("description"))
                    .and_then(|d| d.as_str())
                    .unwrap_or("")
                    .to_string();
                rows.push((path, ty, default, desc));
            }
        }
    } else if let Some(default) = wrapper_default {
        let ty = s
            .get("type")
            .and_then(|t| t.as_str())
            .unwrap_or("object")
            .to_string();
        let default = if default.is_null() {
            "-".into()
        } else {
            default.to_string()
        };
        rows.push((prefix.to_string(), ty, default, String::new()));
    } else if let Some(any) = s.get("anyOf").and_then(|a| a.as_array()) {
        for alt in any {
            if alt.get("type").and_then(|t| t.as_str()) != Some("null") {
                collect_doc_fields(alt, root, prefix, rows);
                break;
            }
        }
    }
}

fn resolve_ref<'a>(
    schema: &'a serde_json::Value,
    root: &'a serde_json::Value,
) -> &'a serde_json::Value {
    match schema.get("$ref").and_then(|r| r.as_str()) {
        Some(ref_path) => {
            let key = ref_path.rsplit('/').next().unwrap_or_default();
            root.get("$defs")
                .or_else(|| root.get("definitions"))
                .and_then(|d| d.get(key))
                .unwrap_or(schema)
        }
        None => schema,
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            operation_directory: Default::default(),
            gateway: Default::default(),
            proxy: Default::default(),
            recorder: Default::default(),
            replay: Default::default(),
            script_store: Default::default(),
            control: Default::default(),
            telemetry: Default::default(),
            mcp: McpConfig::default(),
            tool: Default::default(),
            vcr: Default::default(),
            service_groups: std::collections::HashMap::new(),
        }
    }
}

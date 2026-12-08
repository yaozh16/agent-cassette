//! 根配置：AppConfig（强类型装配）与 section 注册表。

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default)]
    pub operation_directory: OperationDirectoryConfig,
    pub gateway: GatewayConfig,
    pub proxy: ProxyConfig,
    pub recorder: RecorderConfig,
    pub replay: ReplayConfig,
    pub script_store: ScriptStoreConfig,
    pub control: ControlConfig,
    pub telemetry: TelemetryConfig,
    #[serde(default)]
    pub mcp: McpConfig,
    #[serde(default)]
    pub tool: crate::tool::ToolConfig,
    #[serde(default)]
    pub vcr: crate::vcr::VcrConfig,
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
        crate::config_loader::load(s)
    }
}

/// section 注册表：运行时装配与生成/UI 消费共用的唯一映射。
pub fn config_sections() -> Vec<SectionSpec> {
    vec![
        SectionSpec::new(
            "operation_directory",
            OperationDirectoryConfig::schema,
            OperationDirectoryConfig::summary(),
            OperationDirectoryConfig::example(),
        ),
        SectionSpec::new(
            "gateway",
            GatewayConfig::schema,
            GatewayConfig::summary(),
            GatewayConfig::example(),
        ),
        SectionSpec::new(
            "proxy",
            ProxyConfig::schema,
            ProxyConfig::summary(),
            ProxyConfig::example(),
        ),
        SectionSpec::new(
            "recorder",
            RecorderConfig::schema,
            RecorderConfig::summary(),
            RecorderConfig::example(),
        ),
        SectionSpec::new(
            "replay",
            ReplayConfig::schema,
            ReplayConfig::summary(),
            ReplayConfig::example(),
        ),
        SectionSpec::new(
            "script_store",
            ScriptStoreConfig::schema,
            ScriptStoreConfig::summary(),
            ScriptStoreConfig::example(),
        ),
        SectionSpec::new(
            "control",
            ControlConfig::schema,
            ControlConfig::summary(),
            ControlConfig::example(),
        ),
        SectionSpec::new(
            "telemetry",
            TelemetryConfig::schema,
            TelemetryConfig::summary(),
            TelemetryConfig::example(),
        ),
        SectionSpec::new(
            "tool",
            crate::tool::ToolConfig::schema,
            "E2B tool trace",
            "",
        ),
        SectionSpec::new(
            "mcp",
            McpConfig::schema,
            McpConfig::summary(),
            McpConfig::example(),
        ),
        SectionSpec::new(
            "vcr",
            crate::vcr::VcrConfig::schema,
            crate::vcr::VcrConfig::summary(),
            crate::vcr::VcrConfig::example(),
        ),
    ]
}

/// 从配置 schema 默认值生成整份 TOML 模板；`annotate=true` 时每行标注
/// `# default`（默认值）或 `# required`（必填，需填写后启动）。
pub fn render_default_toml(annotate: bool) -> String {
    let mut out = String::new();
    out.push_str("# 由配置 schema 默认值生成的模板。\n");
    out.push_str("# 注释行 # default = 取自默认值；# required = 必填，需填写后启动。\n\n");
    for spec in config_sections() {
        let schema: serde_json::Value = (spec.schema)().into();
        if annotate && !spec.summary.is_empty() {
            out.push_str(&format!("# {}: {}\n", spec.path, spec.summary));
        }
        if annotate && !spec.example.is_empty() {
            for line in spec.example.lines() {
                out.push_str(&format!("#   {line}\n"));
            }
        }
        render_section(&schema, &schema, spec.path, &mut out, annotate);
    }
    out
}

/// 生成配置文档（markdown 表格，字段/类型/默认/说明来自 schema）。
pub fn render_config_docs_md() -> String {
    let mut out = String::from(
        "# 配置参考\n\n<!--\n由 agent-cassette gen-config 从配置 schema 自动生成，请修改 schema 后重新生成。\n-->\n\n",
    );
    for spec in config_sections() {
        let schema: serde_json::Value = (spec.schema)().into();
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
        out.push('\n');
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
                let desc = child
                    .get("description")
                    .or_else(|| v.get("description"))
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

fn render_section(
    schema: &serde_json::Value,
    root: &serde_json::Value,
    path: &str,
    out: &mut String,
    annotate: bool,
) {
    let s = resolve_ref(schema, root);
    if let Some(props) = s.get("properties").and_then(|p| p.as_object()) {
        out.push_str(&format!("[{path}]\n"));
        // 第一遍：本节标量/数组/映射字段（子 section 头之前必须输出完本节的裸键）
        for (k, v) in props {
            let child = resolve_ref(v, root);
            let child_is_object = child.get("properties").is_some()
                || (child.get("type").and_then(|t| t.as_str()) == Some("object")
                    && !is_map_schema(child));
            if child_is_object {
                continue;
            }
            let default = v.get("default").or_else(|| child.get("default"));
            match default {
                Some(d) if !d.is_null() => {
                    emit_desc_options(v, child, out, annotate);
                    let val = json_literal(d);
                    if annotate {
                        if d.is_object() {
                            out.push_str("# default\n");
                        } else {
                            out.push_str(&format!("# default: {val}\n"));
                        }
                    }
                    out.push_str(&format!("{k} = {val}\n"));
                }
                Some(_) => {
                    // 可选字段（null 默认）：以注释形式展示，附说明
                    if annotate {
                        let desc = v
                            .get("description")
                            .or_else(|| child.get("description"))
                            .and_then(|d| d.as_str())
                            .unwrap_or("optional");
                        out.push_str(&format!("# {k}: {desc}\n"));
                    }
                }
                None => {
                    emit_desc_options(v, child, out, annotate);
                    if annotate {
                        out.push_str("# required\n");
                    }
                    out.push_str(&format!("{k} = {}\n", placeholder_literal(child)));
                }
            }
        }
        out.push('\n');
        // 第二遍：递归子 section
        for (k, v) in props {
            let child = resolve_ref(v, root);
            let child_is_object = child.get("properties").is_some()
                || (child.get("type").and_then(|t| t.as_str()) == Some("object")
                    && !is_map_schema(child));
            if child_is_object {
                render_section(v, root, &format!("{path}.{k}"), out, annotate);
            }
        }
    } else if s.get("type").and_then(|t| t.as_str()) == Some("object") && !is_map_schema(s) {
        // 预留/空 section：以注释形式展示并附说明（sshd_config 风格）
        let desc = s
            .get("description")
            .and_then(|d| d.as_str())
            .unwrap_or("reserved, no configurable fields yet");
        out.push_str(&format!("# [{path}] {desc}\n"));
    } else if let Some(default) = schema.get("default") {
        if let Some(map) = default.as_object() {
            out.push_str(&format!("[{path}]\n"));
            if annotate {
                out.push_str("# default\n");
            }
            for (k, v) in map {
                out.push_str(&format!("{k} = {}\n", json_literal(v)));
            }
            out.push('\n');
        } else {
            if annotate {
                out.push_str(&format!("# default: {}\n", json_literal(default)));
            }
            out.push_str(&format!("{path} = {}\n", json_literal(default)));
        }
    }
}

/// additionalProperties 为对象（schema）时是 map 类配置（如 mode_enable）；
/// 为 false/缺省时是普通对象。
fn is_map_schema(s: &serde_json::Value) -> bool {
    s.get("additionalProperties")
        .map(|v| v.is_object())
        .unwrap_or(false)
}

fn emit_desc_options(
    v: &serde_json::Value,
    child: &serde_json::Value,
    out: &mut String,
    annotate: bool,
) {
    if !annotate {
        return;
    }
    let desc = v
        .get("description")
        .or_else(|| child.get("description"))
        .and_then(|d| d.as_str())
        .unwrap_or("");
    let enum_opts: Vec<&str> = child
        .get("enum")
        .and_then(|e| e.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    if !desc.is_empty() {
        // 多行 description（doc comment 换行）逐行补 # 前缀，防止泄漏为裸 TOML。
        for line in desc.lines() {
            out.push_str(&format!("# {line}\n"));
        }
    }
    if !enum_opts.is_empty() {
        out.push_str(&format!("# options: {}\n", enum_opts.join(" | ")));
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

fn json_literal(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => toml::Value::String(s.clone()).to_string(),
        serde_json::Value::Array(items) => {
            let arr: Vec<toml::Value> = items.iter().filter_map(json_to_toml).collect();
            toml::Value::Array(arr).to_string()
        }
        serde_json::Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .filter_map(|(k, v)| json_to_toml(v).map(|tv| format!("{k} = {tv}")))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
    }
}

fn json_to_toml(v: &serde_json::Value) -> Option<toml::Value> {
    match v {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(toml::Value::Boolean(*b)),
        serde_json::Value::Number(n) => n
            .as_i64()
            .map(toml::Value::Integer)
            .or_else(|| n.as_f64().map(toml::Value::Float)),
        serde_json::Value::String(s) => Some(toml::Value::String(s.clone())),
        serde_json::Value::Array(a) => Some(toml::Value::Array(
            a.iter().filter_map(json_to_toml).collect(),
        )),
        serde_json::Value::Object(m) => {
            let mut t = toml::map::Map::new();
            for (k, v) in m {
                if let Some(tv) = json_to_toml(v) {
                    t.insert(k.clone(), tv);
                }
            }
            Some(toml::Value::Table(t))
        }
    }
}

fn placeholder_literal(s: &serde_json::Value) -> String {
    match s.get("type").and_then(|t| t.as_str()) {
        Some("array") => s
            .get("items")
            .map(|items| format!("[{}]", placeholder_literal(items)))
            .unwrap_or_else(|| "[]".into()),
        Some("string") => s
            .get("enum")
            .and_then(|e| e.as_array())
            .and_then(|e| e.first())
            .and_then(|v| v.as_str())
            .map(|v| json_literal(&serde_json::json!(v)))
            .unwrap_or_else(|| "\"CHANGE_ME\"".into()),
        Some("integer") => "0".into(),
        Some("number") => "0.0".into(),
        Some("boolean") => "false".into(),
        _ => "\"CHANGE_ME\"".into(),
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

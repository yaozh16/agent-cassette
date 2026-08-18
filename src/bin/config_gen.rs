//! 配置生成器：从 section 注册表（JsonSchema）生成 config.example.toml 与配置文档。
//!
//! 用法：config_gen [example.toml 输出路径] [配置文档输出路径]

use agent_cassette::common::config::Config;
use agent_cassette::config::config_sections;
use serde_json::Value;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("dump") {
        let app: Value = agent_cassette::config::AppConfig::schema().into();
        let defs = app
            .get("$defs")
            .and_then(|d| d.as_object())
            .map(|d| d.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        println!("===== AppConfig =====");
        println!("$defs: {}", defs.join(", "));
        for spec in config_sections() {
            let schema: Value = (spec.schema)().into();
            println!("===== {} =====", spec.path);
            println!(
                "{}",
                serde_json::to_string_pretty(&schema).unwrap_or_default()
            );
        }
        return Ok(());
    }
    let example_path = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "config.example.toml".into());
    let doc_path = args.get(2);

    let example = render_example_toml();
    std::fs::write(&example_path, example)?;
    println!("wrote {example_path}");

    if let Some(doc) = doc_path {
        let md = render_docs_md();
        std::fs::write(doc, md)?;
        println!("wrote {doc}");
    }
    Ok(())
}

fn render_example_toml() -> String {
    let mut root = toml::map::Map::new();
    for spec in config_sections() {
        let schema: Value = (spec.schema)().into();
        if let Some(value) = schema_to_toml(&schema, &schema, &mut 0) {
            root.insert(spec.path.to_string(), value);
        }
    }
    let mut out = String::from(
        "# 生成的示例配置：由 config_gen 从配置 schema 生成，请勿手改。\n\
         # 必填字段为 CHANGE_ME 占位；可选字段未列出时使用默认值。\n\
         # 服务组可选：追加 [service_groups.<id>] section（策略/剧本/启用模式）。\n\n",
    );
    out.push_str(&toml::to_string_pretty(&toml::Value::Table(root)).unwrap_or_default());
    out
}

fn render_docs_md() -> String {
    let mut out =
        String::from("# 配置参考\n\n> 本文档由 config_gen 从配置 schema 自动生成，请勿手改。\n\n");
    for spec in config_sections() {
        let schema: Value = (spec.schema)().into();
        out.push_str(&format!("## {}\n\n", spec.path));
        out.push_str("| 字段 | 类型 | 默认 | 说明 |\n|---|---|---|---|\n");
        let mut rows = Vec::new();
        collect_fields(&schema, &schema, &spec.path.to_string(), &mut rows, &mut 0);
        for (path, ty, default, desc) in rows {
            out.push_str(&format!("| `{path}` | `{ty}` | `{default}` | {desc} |\n"));
        }
        out.push('\n');
    }
    out
}

fn resolve<'a>(schema: &'a Value, root: &'a Value, depth: &mut usize) -> &'a Value {
    *depth += 1;
    if *depth > 32 {
        return schema;
    }
    let out = match schema.get("$ref").and_then(|r| r.as_str()) {
        Some(ref_path) => {
            let key = ref_path.rsplit('/').next().unwrap_or_default();
            root.get("$defs")
                .or_else(|| root.get("definitions"))
                .and_then(|d| d.get(key))
                .unwrap_or(schema)
        }
        None => schema,
    };
    *depth -= 1;
    out
}

fn json_to_toml(v: &Value) -> Option<toml::Value> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(toml::Value::Boolean(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(toml::Value::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Some(toml::Value::Float(f))
            } else {
                None
            }
        }
        Value::String(s) => Some(toml::Value::String(s.clone())),
        Value::Array(items) => {
            let mut arr = toml::value::Array::new();
            for it in items {
                if let Some(t) = json_to_toml(it) {
                    arr.push(t);
                }
            }
            Some(toml::Value::Array(arr))
        }
        Value::Object(m) => {
            let mut table = toml::map::Map::new();
            for (k, v) in m {
                if let Some(t) = json_to_toml(v) {
                    table.insert(k.clone(), t);
                }
            }
            Some(toml::Value::Table(table))
        }
    }
}

fn schema_to_toml(schema: &Value, root: &Value, depth: &mut usize) -> Option<toml::Value> {
    if let Some(default) = schema.get("default") {
        return json_to_toml(default);
    }
    let s = resolve(schema, root, depth);
    if let Some(default) = s.get("default") {
        return json_to_toml(default);
    }
    match s.get("type").and_then(|t| t.as_str()) {
        Some("object") => {
            let mut table = toml::map::Map::new();
            if let Some(props) = s.get("properties").and_then(|p| p.as_object()) {
                for (k, v) in props {
                    if let Some(child) = schema_to_toml(v, root, depth) {
                        table.insert(k.clone(), child);
                    }
                }
            }
            Some(toml::Value::Table(table))
        }
        Some("array") => {
            let item = s.get("items");
            let example = item
                .map(|it| schema_to_toml(it, root, depth))
                .flatten()
                .map(|v| vec![v])
                .unwrap_or_default();
            Some(toml::Value::Array(example))
        }
        Some("string") => {
            if let Some(enum_values) = s.get("enum").and_then(|e| e.as_array()) {
                enum_values
                    .first()
                    .and_then(|v| v.as_str())
                    .map(|v| toml::Value::String(v.to_string()))
            } else {
                Some(toml::Value::String("CHANGE_ME".into()))
            }
        }
        Some("integer") => Some(toml::Value::Integer(0)),
        Some("number") => Some(toml::Value::Float(0.0)),
        Some("boolean") => Some(toml::Value::Boolean(false)),
        _ => {
            // anyOf（Option 等）：取第一个非 null 分支
            if let Some(any) = s.get("anyOf").and_then(|a| a.as_array()) {
                for alt in any {
                    if alt.get("type").and_then(|t| t.as_str()) != Some("null") {
                        if let Some(v) = schema_to_toml(alt, root, depth) {
                            return Some(v);
                        }
                    }
                }
            }
            None
        }
    }
}

fn collect_fields(
    schema: &Value,
    root: &Value,
    prefix: &str,
    rows: &mut Vec<(String, String, String, String)>,
    depth: &mut usize,
) {
    let wrapper_default = schema.get("default");
    let s = resolve(schema, root, depth);
    if let Some(props) = s.get("properties").and_then(|p| p.as_object()) {
        for (k, v) in props {
            let path = format!("{prefix}.{k}");
            let child = resolve(v, root, depth);
            if child.get("properties").is_some() {
                collect_fields(child, root, &path, rows, depth);
            } else {
                if let Some(any) = child.get("anyOf").and_then(|a| a.as_array()) {
                    for alt in any {
                        if alt.get("type").and_then(|t| t.as_str()) != Some("null") {
                            collect_fields(alt, root, &path, rows, depth);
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
                collect_fields(alt, root, prefix, rows, depth);
                break;
            }
        }
    }
}

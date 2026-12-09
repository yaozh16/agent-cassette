//! 配置自管理契约：对象级 from_json / to_json / schema / validate，零 section 感知、不直接吃原始文本。

use schemars::JsonSchema;

use crate::common::helpers::error::Result;

/// 配置自管理 trait：每个 config 只消费结构化 JSON 对象，不感知 section。
/// 文件级 TOML 入口仅由根配置（AppConfig）提供（`from_toml_str`）。
pub trait Config:
    Sized + serde::Serialize + serde::de::DeserializeOwned + JsonSchema + Default
{
    /// 配置组用途说明：每个 config 自己管理，供上层生成器导出为 section 注释。
    fn summary() -> &'static str {
        ""
    }

    /// 跨字段约束校验（默认无）；from_json 边界处调用。
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    /// 从 JSON 对象构造并校验（serde 解析 + validate）。
    fn from_json(v: serde_json::Value) -> Result<Self> {
        let cfg: Self = super::diagnostic::deserialize_json(v)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// 导出为纯 JSON 对象（无 section 前缀）。
    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    /// 自身 JSON Schema（由 JsonSchema derive 生成）。
    fn schema() -> schemars::Schema {
        let mut gen = schemars::SchemaGenerator::default();
        let mut value: serde_json::Value = gen.root_schema_for::<Self>().into();
        // 子字段能表达的默认值由子字段提供；整体缺省另有取值时保留该取值。
        let defs = value.get("$defs").cloned();
        strip_object_defaults(&mut value, defs.as_ref());
        schemars::Schema::try_from(value).unwrap_or_else(|_| gen.root_schema_for::<Self>())
    }
}

fn strip_object_defaults(v: &mut serde_json::Value, defs: Option<&serde_json::Value>) {
    match v {
        serde_json::Value::Object(map) => {
            let properties = map.get("properties").or_else(|| {
                let key = map.get("$ref")?.as_str()?.rsplit('/').next()?;
                defs?.get(key)?.get("properties")
            });
            if let (Some(properties), Some(default)) = (properties, map.get("default")) {
                let overrides_field_default = default.as_object().is_some_and(|fields| {
                    fields.iter().any(|(name, value)| {
                        properties
                            .get(name)
                            .and_then(|field| field.get("default"))
                            .is_some_and(|field_default| field_default != value)
                    })
                });
                if !overrides_field_default {
                    map.remove("default");
                }
            }
            for value in map.values_mut() {
                strip_object_defaults(value, defs);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                strip_object_defaults(item, defs);
            }
        }
        _ => {}
    }
}

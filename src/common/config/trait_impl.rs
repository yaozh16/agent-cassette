//! 配置自管理契约：对象级 from_json / to_json / schema / validate，零 section 感知、不直接吃原始文本。

use schemars::JsonSchema;

use crate::common::helpers::error::{Error, Result};

/// 配置自管理 trait：每个 config 只消费结构化 JSON 对象，不感知 section。
/// 文件级 TOML 入口仅由根配置（AppConfig）提供（`from_toml_str`）。
pub trait Config:
    Sized + serde::Serialize + serde::de::DeserializeOwned + JsonSchema + Default
{
    /// 配置组用途说明：每个 config 自己管理，供上层生成器导出为 section 注释。
    fn summary() -> &'static str {
        ""
    }

    /// 配置示例（TOML 语法片段，多行用换行分隔）；供上层生成器导出为注释。
    fn example() -> &'static str {
        ""
    }

    /// 跨字段约束校验（默认无）；from_json 边界处调用。
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    /// 从 JSON 对象构造并校验（serde 解析 + validate）。
    fn from_json(v: serde_json::Value) -> Result<Self> {
        let cfg: Self =
            serde_json::from_value(v).map_err(|e| Error::Invalid(format!("config json: {e}")))?;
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
        // 只保留“当层取值”的 default：对象节点（有 properties）去掉整块 default，
        // 消费方（生成器/UI）对无 default 的字段下钻子字段找默认。
        let defs = value.get("$defs").cloned();
        strip_object_defaults(&mut value, defs.as_ref());
        schemars::Schema::try_from(value).unwrap_or_else(|_| gen.root_schema_for::<Self>())
    }
}

fn strip_object_defaults(v: &mut serde_json::Value, defs: Option<&serde_json::Value>) {
    match v {
        serde_json::Value::Object(map) => {
            if map.contains_key("properties") {
                map.remove("default");
            } else if let Some(ref_path) = map.get("$ref").and_then(|r| r.as_str()) {
                let key = ref_path.rsplit('/').next().unwrap_or_default();
                let is_object = defs
                    .and_then(|d| d.get(key))
                    .and_then(|t| t.get("properties"))
                    .is_some();
                if is_object {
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

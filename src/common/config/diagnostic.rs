use schemars::JsonSchema;
use serde::de::{DeserializeOwned, IntoDeserializer};
use serde_json::Value;

use crate::common::helpers::error::{Error, Result};

pub(super) fn deserialize_json<T>(value: Value) -> Result<T>
where
    T: DeserializeOwned + JsonSchema,
{
    let deserializer = value.clone().into_deserializer();
    serde_path_to_error::deserialize(deserializer)
        .map_err(|error| build_diagnostic::<T>(&value, &error))
}

fn build_diagnostic<T>(
    value: &Value,
    error: &serde_path_to_error::Error<serde_json::Error>,
) -> Error
where
    T: JsonSchema,
{
    let path = error.path().to_string();
    let path = if path == "." { "<root>" } else { &path };
    let mut generator = schemars::SchemaGenerator::default();
    let root: Value = generator.root_schema_for::<T>().into();
    let schema = schema_for_path(&root, error.path());
    let expected = schema
        .map(describe_expected)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| error.inner().to_string());
    let example = schema
        .map(describe_example)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "refer to config.example.toml".to_string());
    let actual = if error.inner().to_string().starts_with("missing field") {
        "<missing>".to_string()
    } else {
        value_for_path(value, error.path())
            .map(Value::to_string)
            .unwrap_or_else(|| "<unavailable>".to_string())
    };
    Error::configuration(path, expected, example, actual)
}

fn value_for_path<'a>(root: &'a Value, path: &serde_path_to_error::Path) -> Option<&'a Value> {
    let mut value = root;
    for segment in path {
        value = match segment {
            serde_path_to_error::Segment::Map { key }
            | serde_path_to_error::Segment::Enum { variant: key } => value.get(key)?,
            serde_path_to_error::Segment::Seq { index } => value.get(*index)?,
            serde_path_to_error::Segment::Unknown => return None,
        };
    }
    Some(value)
}

fn schema_for_path<'a>(root: &'a Value, path: &serde_path_to_error::Path) -> Option<&'a Value> {
    let mut schema = root;
    for segment in path {
        schema = resolve_schema(schema, root);
        schema = match segment {
            serde_path_to_error::Segment::Map { key }
            | serde_path_to_error::Segment::Enum { variant: key } => {
                schema.get("properties")?.get(key)?
            }
            serde_path_to_error::Segment::Seq { .. } => schema.get("items")?,
            serde_path_to_error::Segment::Unknown => return None,
        };
    }
    Some(resolve_schema(schema, root))
}

fn resolve_schema<'a>(mut schema: &'a Value, root: &'a Value) -> &'a Value {
    loop {
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            let Some(key) = reference.strip_prefix("#/$defs/") else {
                return schema;
            };
            let Some(resolved) = root.get("$defs").and_then(|defs| defs.get(key)) else {
                return schema;
            };
            schema = resolved;
            continue;
        }
        if let Some(options) = schema.get("anyOf").and_then(Value::as_array) {
            if let Some(option) = options
                .iter()
                .find(|option| option.get("type").and_then(Value::as_str) != Some("null"))
            {
                schema = option;
                continue;
            }
        }
        return schema;
    }
}

fn describe_expected(schema: &Value) -> String {
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return format!(
            "one of {}",
            values
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => "a string".to_string(),
        Some("integer") => "an integer".to_string(),
        Some("number") => "a number".to_string(),
        Some("boolean") => "a boolean".to_string(),
        Some("array") => "an array".to_string(),
        Some("object") => "an object".to_string(),
        Some(value) => format!("a {value}"),
        None => String::new(),
    }
}

fn describe_example(schema: &Value) -> String {
    if let Some(default) = schema.get("default") {
        return default.to_string();
    }
    if let Some(value) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|values| values.first())
    {
        return value.to_string();
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => "\"value\"".to_string(),
        Some("integer") | Some("number") => "1".to_string(),
        Some("boolean") => "true".to_string(),
        Some("array") => "[]".to_string(),
        Some("object") => "[section]".to_string(),
        _ => String::new(),
    }
}

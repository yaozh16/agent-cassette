use serde_json::Value;
pub(crate) fn merge(base: &mut Value, patch: Value) {
    if let (Some(dst), Value::Object(src)) = (base.as_object_mut(), &patch) {
        for (key, value) in src {
            merge(dst.entry(key).or_insert(Value::Null), value.clone())
        }
    } else {
        *base = patch
    }
}

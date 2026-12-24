use super::Dataset;
use crate::workload::storage::{read, Result, Store};
use serde_json::Value;

impl Dataset {
    pub fn parse(input: Value) -> Result<Dataset> {
        let mut d: Dataset = serde_json::from_value(input.clone())?;
        if let Some(path) = input["sandbox_template_map_path"].as_str() {
            d.sandbox_template_map = read(path)?
        }
        d.path = d.path.canonicalize()?;
        d.trajectory_dir = d.path.join(&d.trajectory_dir).canonicalize()?;
        if d.name.is_empty() {
            d.name = d
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into();
        }
        Ok(d)
    }
    pub fn register(&self, store: &Store) -> Result<Value> {
        let mut data = self.inspect()?;
        data.as_object_mut().unwrap().remove("traces");
        store.put("datasets", &self.name, &data)?;
        Ok(data)
    }
}

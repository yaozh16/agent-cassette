//! Workload catalog files and detailed task and observation records.
use super::JobStore;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub(crate) fn read<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub(crate) fn save(path: &Path, value: impl Serialize) -> Result<()> {
    let pending = path.with_extension("pending");
    fs::write(&pending, serde_json::to_vec(&value)?)?;
    fs::rename(pending, path)?;
    Ok(())
}
pub(crate) fn append(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(&line)?;
    Ok(())
}
pub(crate) struct Store {
    root: PathBuf,
    pub jobs: Arc<JobStore>,
    writer: Mutex<()>,
}
impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        for kind in ["datasets", "profiles", "templates"] {
            fs::create_dir_all(root.join(kind))?
        }
        Ok(Self {
            jobs: Arc::new(JobStore::open(&root)?),
            root,
            writer: Mutex::new(()),
        })
    }
    pub fn path(&self, kind: &str, name: &str) -> PathBuf {
        let file = name.replace('%', "%25").replace('/', "%2F");
        self.root.join(kind).join(format!("{file}.json"))
    }
    pub fn put(&self, kind: &str, name: &str, value: &impl Serialize) -> Result<()> {
        let _guard = self.writer.lock().unwrap();
        save(&self.path(kind, name), value)
    }
    pub fn list(&self, kind: &str) -> Result<Vec<Value>> {
        let mut rows = vec![];
        for entry in fs::read_dir(self.root.join(kind))? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                rows.push(read(&path)?)
            }
        }
        rows.sort_by_key(|v: &Value| v["name"].to_string());
        Ok(rows)
    }
}

impl JobStore {
    pub fn records(&self, id: u64, file: &str, offset: usize, limit: usize) -> Result<Vec<Value>> {
        let path = self.directory(id).join(file);
        if !path.exists() {
            return Ok(vec![]);
        }
        let mut lines = BufReader::new(fs::File::open(path)?);
        let mut line = String::new();
        let mut rows = Vec::new();
        let mut index = 0;
        while rows.len() < limit && lines.read_line(&mut line)? > 0 && line.ends_with('\n') {
            if index >= offset {
                rows.push(serde_json::from_str(&line)?)
            }
            index += 1;
            line.clear();
        }
        Ok(rows)
    }
}
